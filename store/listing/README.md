# Microsoft Store listing

This is a draft for the first MSIX submission. Partner Center assigned the [package identity](../identity.json) and product ID 9NFSRK82LLMS. The listing has not been certified or published. Copy the fields from [listing.json](listing.json), [description.txt](description.txt) and [certification-notes.txt](certification-notes.txt) into Partner Center. The JSON is a project reference and is not the Partner Center CSV import format.

## Product and properties

| Field | Proposed value |
| --- | --- |
| Product name | ClipSync - Shared Replays |
| Publisher display name | ClipSync |
| Language | English (United States) |
| Category | Photo + video |
| Device family | Windows Desktop, x64 |
| Minimum OS | Windows 10 version 2004, build 19041 |
| Price | Free |
| Audience and discoverability | Public, available and discoverable in the Store |
| Markets | All eligible markets, subject to the publisher's review |
| Website | https://github.com/alvin-cmd/ClipSync |
| Support contact | clipsync.support@gmail.com |
| Privacy policy | https://github.com/alvin-cmd/ClipSync/blob/main/PRIVACY.md |
| Accesses, collects or transmits personal information | Yes |

The privacy URL must be publicly reachable from the default branch before submission. The app transmits user-chosen names, recorder status, peer and network information, and clips to lobby participants and network services. Review [the privacy policy](../../PRIVACY.md) and [content guidelines](../../CODE_OF_CONDUCT.md) before publishing.

The Store controls account verification, legal publisher information and display-name availability. Use the support address above in public support fields. Review the customer-facing preview and any required legal disclosures before submission. Keep personal contact details in private account fields only.

## Listing text and images

- Paste the full plain-text description from [description.txt](description.txt). The separate recorder requirement appears first.
- Paste the short description and individual features from [listing.json](listing.json). Leave What's new blank for a first submission.
- Enter the listed search terms individually. They avoid third-party product names and pricing terms.
- Upload the desktop PNG screenshots in the order listed in the JSON and enter their captions. Use the [poster](images/poster-1440x2160.png), [box art](images/box-2160x2160.png), [app tile](images/app-tile-300.png) and [text-free hero](images/hero-1920x1080.png) in the corresponding slots. The designs leave room for Store overlays.
- Use the minimum hardware and system requirements in the JSON where applicable. A supported replay recorder is needed to save clips. OBS requires its local WebSocket server and Replay Buffer for its integration.
- Review product declarations and system requirements against the actual package. The app uses the desktop full-trust capability for global hotkeys, tray integration and recorder communication.

## Regenerate images

On Windows, run the following from the repository root in PowerShell 7. The first command renders the project mark, package logos, listing tile and hero art. The second opens a native test window and replaces the four listing screenshots using simulated recorder statuses and local test peers.

```powershell
./store/assets/Generate.ps1
cargo test --release --locked --bin clipsync capture_store_listing -- --ignored --nocapture
```

Run the capture alone on an unlocked desktop with enough space for a 1366 × 850 logical-pixel window. The captured image size depends on display scaling. The provided captures are 1708 × 1063 pixels. Check the image dimensions with `pwsh -NoProfile -File tests/store-assets.Tests.ps1` and inspect the screenshots for current UI text and sample data before uploading. The capture uses test-only peers and does not trigger a real recorder.

## Certification and privacy

1. Reserve the name in Partner Center and use the exact identity values from the app's product identity page to build its MSIX. A candidate package with placeholder identity must not be submitted.
2. Upload the matching package, allow Partner Center package validation to finish and review any warnings.
3. Enter the notes from [certification-notes.txt](certification-notes.txt). The app has no account sign-in. Testing actual replay capture requires a separate recorder and game.
4. Complete the age-rating questionnaire accurately. Players exchange user-generated videos and display names. Describe the app's private peer sharing, reporting route and content guidelines. Evaluate the questions against the actual content and features. Microsoft assigns the rating.
5. Review the privacy declaration, screenshots and listing preview. Confirm the publisher display name and public support email. Private account and legal requirements remain with the publisher.
6. Review pricing and markets. The proposed free public release has no trial, subscriptions or in-app purchases.
7. Save the draft and leave the final submission to the publisher. Certification and publication must be confirmed in Partner Center.

## Activate the Store download

After the listing is publicly available, use the product URL shown by Microsoft Store. From the repository root with PowerShell 7 run the command below, replacing the example with the actual public URL.

```powershell
./scripts/Set-StoreListingUrl.ps1 -PublishedStoreUrl 'https://apps.microsoft.com/detail/9NFSRK82LLMS'
```

The script verifies the official HTTPS host, product ID, public response and ClipSync page title before updating the primary README badge and installation instructions. It preserves the portable link and writes the checked URL to `store/listing/store-link.json`. Use `-WhatIf` to validate without changing files. Review and commit the changes through the normal release process. The script does not submit or publish anything.

## Microsoft references

- [MSIX submission overview](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/create-app-submission)
- [App properties](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/enter-app-properties)
- [Categories and subcategories](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/categories-and-subcategories)
- [Listing text](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/add-and-edit-store-listing-info)
- [Screenshots and images](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/screenshots-and-images)
- [Privacy and support](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/support-info)
- [Certification notes](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/manage-submission-options)
- [Microsoft Store policies](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies)
- [Readiness checklist](https://learn.microsoft.com/en-us/windows/apps/publish/store-readiness-checklist)
