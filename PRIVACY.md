# ClipSync privacy policy

## What ClipSync uses

ClipSync is a peer-to-peer replay sharing tool. It uses your chosen nickname, recorder selection and status, a temporary peer identity, and lobby membership to connect players. Lobby members can see these details. Direct connections may reveal your public IP address to other members. The app does not require a ClipSync account.

Creating or joining a lobby can contact public lookup and relay services used by iroh. These services receive network information such as IP addresses. Hosting may publish a temporary lookup record for the short invite code. Withdrawal is attempted when the lobby ends. Service logs and cached records may persist under the operators' policies. A full invite can bypass short-code lookup. Keep all invites private.

## Recordings and sharing

Other lobby members can request a save using your configured recorder shortcut or local OBS connection. Recorders control what they capture. A clip may contain voice, usernames, screen content and embedded metadata. ClipSync sends clips to the host for forwarding to the other lobby members after you approve each send. Automatic sharing requires a separate opt-in for the current roster and applies to matching OBS recordings. The host can access shared files and recipients can retain copies.

Connections use encrypted QUIC transport. A host can read the files it forwards. A network path change can reroute data already in flight. Pausing, leaving or changing the roster stops new transfers and revokes automatic sharing permission. Copies already delivered cannot be recalled. Files never open automatically.

## Local storage and controls

Settings, including nickname, shortcuts, sharing preference, optional recording folder and OBS port, are stored on your PC. The OBS password stays in memory for the session. Portable builds use %LOCALAPPDATA%\ClipSync. Store builds use the app's package LocalState\ClipSync folder. Received clips are saved in the Inbox subfolder. Windows may retain notification data and clipboard history may retain invites.

My clips lists local videos in the recorder folder, folders you add, the inbox and saved edits. ClipSync stores links to added folders, chosen videos and matched replay paths in library.json. You can unlink them in My clips. Browsing the gallery reads names, sizes and dates. ClipSync uses Windows media services on this PC to make thumbnails for visible local recordings and edits, play videos and save edits. When you separate audio, ClipSync reads the first audio stream on your PC to draw its waveform. Thumbnails and waveform levels stay in memory. Loading a thumbnail for an incoming clip requires an explicit click. Edits are saved as separate MP4 files in the Edits subfolder. Originals stay in place. Saving an edit does not send it to the lobby or recall copies already shared.

Change settings in the app, pause or leave a lobby, and use Manual sharing to stop automatic sharing. Open the inbox to access received files. To remove local data, exit ClipSync and delete the relevant settings, library links, edits and inbox files after backing up anything you want to keep. Uninstalling the Store app may remove package data. Other players and service operators control their own copies.

## Content guidelines and reports

See the [content guidelines](CODE_OF_CONDUCT.md) for expectations about sharing and display names. Join trusted players only. Hosts can remove a player and lock the lobby. End the lobby to replace a leaked invite.

Use Report content / support in Privacy & help to email clipsync.support@gmail.com. Describe the issue and provide the lobby slot and relevant context if safe. Avoid sending harmful files or private information. Reports are reviewed by the maintainer. The maintainer can provide guidance and address violations within the project's control. ClipSync does not operate a central content library and cannot delete copies held by peers.

## Contact

For privacy questions or requests, email clipsync.support@gmail.com. This policy applies to ClipSync. Third-party recorders and network service operators have their own policies.
