# Multiplayer

Use the same PhiStudio build on all devices. One open editor hosts up to five guests. Direct invitations work without an account or directory. An optional HTTPS directory provides public discovery and short codes. The PSM6 protocol requires an updated application on every device. Older PhiStudio builds and RPE Next servers cannot join.

## Start and join

1. Open **Projects → Multiplayer**. Use the search at the top to filter rooms. Select **Create room** to choose a project or create a chart. The project picker has its own search for chart names and source filenames. Selecting the current project keeps unsaved edits. You can also open **File → Multiplayer** inside an existing chart. Enter your player name, set the room name and capacity (2–6 people including the host), and select **Create room**. To change the network mode first, expand **Connection settings**.
2. For a private room, use **Copy invitation** and share the complete text privately. Admitted participants receive the chart, referenced media and project imports. Editors can also change embedded data and shader sources. Player names are self-reported.
3. Guests choose **Projects → Multiplayer → Join room** or **File → Multiplayer** in the editor. Save any local work, enter a name, paste the invitation or code and select **Join room**. Joining downloads the chart and its resources for the session. Only join rooms you trust.
4. Close the window to edit. Reopen it for participant names, lines, beats, confirmation status and host revision. Wait for the host to confirm changes before leaving. Returning to Projects or replacing the document disconnects the editor.

## Local copies

Both switches start off. The host sets **Allow guests to save local copies** in **Create room**. Saved room profiles remember this choice. Guests can enable **Settings → Multiplayer → Save joined projects locally** before joining. The choice applies to the next join. The room window shows the current mode.

| Host allows copies | Guest saves on join | Result |
| --- | --- | --- |
| Off | Either | Temporary session. Saving a copy and exporting the project or its resources are disabled. |
| On | Off | Temporary session. **File → Save a copy** creates an independent snapshot in Projects with the current edits and resources. The guest stays in the room. |
| On | On | Each fresh join adds the initial download to Projects. Use **Save** for subsequent edits. |

Temporary sessions use an isolated directory for the chart, assets and transfer cache. They have no entry in Projects, automatic versions or recovery checkpoints. Reconnecting keeps the same directory. Leaving closes the temporary chart and returns to Projects or the previous chart. The app removes the directory when the session and its transfers finish. Startup cleanup removes abandoned sessions after a crash. Standalone editors without a project library always use temporary sessions and offer a project export when copies are allowed.

These limits apply to the built-in client. A guest needs the chart and resources to edit or view them. A modified client could retain them. Share sensitive projects only with trusted participants. Disabling copies does not delete copies saved earlier.

## Room browser

- **My rooms** stores profiles for managed projects when **Save in My rooms** is checked. Opening a profile loads the local project and shows setup again. Confirm creation to go online. Forgetting the profile removes its local ownership key. The chart stays in Projects.
- **Private** uses direct invitations. **Unlisted** provides a ten-character code. **Public room** also lists the room under **Public** and initially selects viewer access for new guests. Verify the access setting before publishing. The same local copy policy applies to editors and viewers.
- **Public** shows up to 100 active listings. Search filters the current list. Refresh to query the directory. **Open rooms only** hides full and locked rooms. **Recent** and **Favorites** keep room details on the device. Joining a directory room by code gets the current invitation. For a private room, paste a new invitation after restarting.
- A saved directory room keeps its code when reopened on the same installation. The host must stay online. The directory receives updates on membership and policy changes and a heartbeat every minute. A missing heartbeat expires the listing after 150 seconds. The directory retains the code, owner digest and room metadata while offline.
- **Room password** encrypts the invitation on the host. Enter the password again when reopening the room. Choose a strong unique passphrase because anyone with the code can obtain the encrypted invitation. Metadata such as title and host name remains visible. A full decrypted invitation grants access without the password. Use a trusted directory and share sensitive projects only with trusted participants.

### Configure a directory

New installations use `https://phistudio-rooms.cikynf.workers.dev` by default. All participants need the same directory for short codes. If you have an older room library with an empty URL, enter this address under **Projects → Multiplayer → Settings** and select **Save**. Clear the field and save to use direct invitations only. The app stores the URL, room profiles, ownership keys and returning guest credentials in `room-library.json` in the private workspace. Keep this file private. Passwords and direct invitations stay out of it.

The optional service uses Cloudflare Workers and D1. It stores connection details for online rooms. Unprotected invitations include the host address and a live invitation secret. The client removes the private LAN candidate before publication. The directory does not relay traffic or store the chart or media. The code supplies the host address automatically. If Internet P2P requires a reverse probe, use **Connect to guest** as described below.

For a new deployment, run these commands from the repository root using a local Wrangler login.

```sh
cd tools/room-directory
npx wrangler login
npx wrangler d1 create phistudio-rooms
cp wrangler.example.jsonc wrangler.jsonc
```

Replace `REPLACE_WITH_DATABASE_ID` in the ignored `wrangler.jsonc` with the returned database ID. Then initialize the database and deploy.

```sh
npx wrangler d1 execute phistudio-rooms --remote --file=schema.sql
npx wrangler deploy
```

Use the published URL in the app. To prefill the URL for new installations, set the build environment variable `PHISTUDIO_ROOM_DIRECTORY` to the HTTPS origin when compiling PhiStudio. An existing local room library keeps its saved setting. No Cloudflare credentials belong in the client. This is an open directory with a per-IP request limit. Check [Workers limits](https://developers.cloudflare.com/workers/platform/limits/) and [D1 limits](https://developers.cloudflare.com/d1/platform/limits/) before sharing it widely. Each listing update writes to D1, and indexes also count toward writes.

## Room management

- The host can select **New guests are viewers** before creating the room or while hosting. Private rooms start with editor access by default. Viewers can navigate and play. Only editors and the host can submit chart edits.
- In **File → Multiplayer**, the host can grant editing, switch a participant to view only, lock entry or remove a guest. Switching someone to view only also makes new arrivals viewers. Removing a guest requires confirmation and additionally locks entry. Reopening the room admits fresh identities under the selected default role. Use a new invitation to exclude previous invitation holders.
- The host checks admission before transferring the manifest and media, and checks editing rights again when applying a queued proposal. If access changes while a guest has unconfirmed edits, synchronization may end. Temporary sessions discard unsaved changes on exit.
- Permissions use a private random credential for automatic retries. These retries can enter a locked room. Direct manual joins use fresh credentials. For directory joins the guest keeps a separate credential per directory and code. Saved host profiles remember explicit roles, removals and upload grants by credential digest. Reinstalling or clearing local data can create a new identity. A lock keeps new participants out. It cannot revoke downloaded copies.

## Participants and chat

Open **Windows → Participants** or use **Participants** on the sidebar home page. The panel supports docking, following, jumping to peers, muting chat, hiding timeline markers and host moderation. The Multiplayer button opens connection and room controls.

The speech bubble at the top left of the grid opens the last 100 room messages. Its badge counts unread messages from unmuted participants. The open chat leaves the editor interactive outside its window. Scroll up to read older messages. New messages follow the bottom only when you are already there. **Ping** attaches your line and playback position to a message, even with no text. **Go to ping** jumps to that position. The host limits messages per participant over two seconds (five by default). Messages stay in memory and new participants can see recent history. Under **Settings → Multiplayer → Chat**, turn off **Chat overlay** to hide incoming messages on the grid while keeping the chat button. Set the message rate and guest deletion limits under **Host controls**.

The host can require approval for proposals removing many tracked objects. The default threshold is 100. Set it to zero to disable the check. Rejection lets the guest take the room version or leave the session. This check covers removed identities in one proposal. It cannot prevent every destructive edit.

## Mobile presence

Open **Settings → Multiplayer → Presence**. Participant lines, nicknames, seek bar markers, other judge lines and smoothing start enabled. Lines use 40% opacity. Markers stay visible during playback and fade after 30 seconds of inactivity. Set the timeout to zero to keep them visible. Disabling **Show participants** hides the overlays locally while editing and synchronization continue.

The note and event grids show each participant at their current beat on the matching judge line. Multi-line mode uses the visible column. A short ruler tick marks a participant working on another line. Passive overlays leave grid gestures and the seek bar available. Shader and noise field grids show positions across both panels. Shader grids convert chart beats through song time to the shader tempo. Positions outside the visible grid have no edge controls.

Use **Go to participant** in the room window for a single jump, **Follow** for continuous navigation or **Show on timeline** to control one person's visibility. Manual navigation, local playback, stopping follow and the participant leaving all end following.

Mouse pointers use arrows. During scrubbing and pinching, the sending device keeps captured touches on its grid. Other editors show each ring only when its chart position is in view. Single touches use rings that fade after release. During a pinch, each active finger on the grid gets a separate ring, up to 16 per participant. The note grid uses chart X and beat, other grids use relative pane width and grid beat. In **Settings → Multiplayer**, use **Cursors and selections** for what you see and **What I share** for what other people see. Peers can see up to 512 selected notes, events and Storyboard objects by stable ID. Moved notes and Hold drafts use the local note skin and selection geometry with the participant’s outline color. The preview switch also shows box selections and creation intervals for every standard event and Storyboard track, shader effects, Noise Fields and their animation keys. View the same line and event layer or select the same effect or field to see its keys. Previews clear on release or cancellation and do not enter history. The visible part of a box or Hold stays on the grid when the pointer leaves it. These indicators do not lock objects.

Select a single tracked note, event or Storyboard object to see available creator and last-editor information in Properties. Times show elapsed seconds. The host records changes observed since room creation. Earlier creators are unknown. Guests receive attribution for their shared selection, so turning off selection sharing also hides attribution on that guest. Names are self-reported. Credits are session data and do not enter exported charts.

## Connections

- **Direct TCP** defaults to a local IPv4 address and an automatic port. For public access enter a reachable IPv4 address and a fixed port. Forward that TCP port to the host on the router, or enter the router's private IPv4 address to request an optional NAT-PMP lease. The editor renews the lease and requests removal on close. A mapping on the local router cannot open an upstream carrier NAT.
- **IPv6** uses TCP. Leave the address and port blank for automatic selection. The host checks for a local global IPv6 address and an outbound route before issuing an invitation. You can also specify a global IPv6 address assigned to the host. The guest checks its route to the host before connecting. These checks send no application data. Both devices need IPv6 connectivity and the host firewall must allow incoming TCP on the chosen port.
- **Internet P2P** uses QUIC over UDP. The editors query [Cloudflare STUN](https://developers.cloudflare.com/realtime/turn/faq/) at `stun.cloudflare.com:3478` from the socket used for the peer connection. This reveals the public endpoint to STUN. Chart data and files travel between the editors. The host needs a STUN response to create an Internet P2P room. For offline use, select direct TCP.
- **Automatic LAN in Internet P2P** works with a single invitation. It contains the public UDP endpoint, the room certificate and a private IPv4 address with the local UDP port when available. The guest gives LAN a 100 ms head start, then tries the public address while the LAN handshake is still pending. Both routes require the same certificate. Only the winning connection joins the room. This lets guests on the same Wi-Fi connect even if the router cannot loop public traffic back into the LAN. Guests can still attempt a connection if their own STUN query fails.

The room window shows the guest's connection route after admission. The host sees the route for each guest in the participant list. The host classifies the connection by the observed peer address, which can differ from the address the guest used when a router translates traffic.

### Room codes and optional TCP relay

For private rooms with direct IPv4 or relayed IPv4, **Copy room code** gives a 32-character alternative to the invitation. Paste it in the same join field. The code encodes the endpoint and the entire 128-bit secret. Keep it private. Private QUIC rooms use the full invitation including the host certificate.

For networks that block incoming connections, run `python3 tools/room-relay.py --bind 0.0.0.0 --port 7401` on a reachable machine with Python 3.11 or newer. Restrict access and bandwidth with a firewall. The example relay defaults to loopback, pairs waiting sockets by a digest of the invitation secret and forwards encrypted room traffic. It sees IP addresses, the digest, traffic sizes and timing. It provides no accounts or public room directory.

Before hosting, enter the reachable **IP:port** in **Connection settings → TCP relay**. Both devices connect outwards to this endpoint. Guests only need the invitation or code. Clear the field to restore direct connection settings. Relay mode is explicitly selected when creating a room. A failed P2P attempt does not automatically contact a relay.

### If Internet P2P stalls

1. While **Connecting…** is visible, the guest copies the public IPv4 address and port using **Copy all** and sends it privately to the host. This address is available only if guest STUN discovery succeeded.
2. The host pastes the address into the open room and presses **Connect to guest**. The host sends UDP probes for ten seconds to help the guest's ongoing connection through NAT. The countdown ends early if the room admits a guest from that exact endpoint. A different mapping can prevent confirmation even if the guest joins. Check the participant list.
3. Keep both apps in the foreground. The guest retries the handshake for up to a minute using the same port. Each new join attempt can get a new address, so copy it again when retrying.

The invitation exchange provides signaling. There is no TURN fallback. UDP blocking, endpoint-dependent NAT, changing public addresses and inbound filtering can prevent a connection. Try reachable IPv6 or a public IPv4 port, or swap hosts. Use the complete copied invitation, including the certificate for P2P.

## Files and editing

At room creation the host shares referenced audio, images, fonts and shaders along with media previously imported into `phistudio-media/`. Importing or replacing a file in **Project Resources** automatically sends it to the room, even before a line uses it. The line texture picker also shares new imports. No publish or download confirmation is required.

The host can enable **Allow resource uploads** separately for each editor in **Participants**. The permission starts off and switching that editor to view only clears it. Receiving files requires no upload permission. The host checks permission before transfer and again before installing the files. A guest can add imported media and replace shared media. The host rejects replacements that would overwrite unrelated or locally modified files.

Guests install updates before applying edits that use them. A returning guest can receive missed updates. Changes made outside PhiStudio and local file deletions do not propagate automatically.

Media uses binary blocks of up to 1 MiB, resumable offsets and a SHA-256 cache. The receiver verifies each staged file before exposing the new project. Limits are 128 MiB per file, 512 MiB total and 1,024 entries. The initial chart and each editing message must fit a 16 MiB encrypted frame.

Joining and reconnecting preserve imported event values, including nonstandard alpha and easing values. New and modified events must still meet the editor’s validation rules.

The host orders proposals. Each connection uses short-lived indices to send native note, event and BPM edits. Complex transactions, new containers and history navigation use validated JSON patches. Alongside these edits, the room synchronizes stable IDs for notes, line events, storyboard events and BPM changes. Even when a deletion and insertion produce identical JSON between polls, the identity change still travels to every participant. The IDs remain outside exported charts. The chart is still cloned on revision changes for validation and recovery. Guests wait 40 ms between exchanges. Latency also depends on network round trips and UI processing. Gestures and modal workflows can delay incoming edits.

## Personal Undo and Redo

Only local actions appear in the editor history. Incoming edits keep the redo branch intact. Undo and Redo publish the corresponding local change through the same host ordering as ordinary edits. Each gesture or batch remains atomic. If a participant deletes a note, their Undo restores the original note with its ID. Placing or pasting an identical note creates a separate object. The first author's Undo cannot delete that copy.

If an object is missing or replay would overwrite a conflicting edit, the whole action stays in history as **Waiting for changes**. The tap leaves the chart unchanged. Another tap can reach an earlier action. When the original is restored, the author can retry Undo. Redo follows the same conflict rules. A new local edit still replaces the redo branch. Viewers retain their history while editing is disabled.

Joining keeps the previous chart out of the room’s Undo history. Recovery after a process restart restores the chart without its in-memory undo stack. When a merge conflicts, **Use room version** discards all unconfirmed guest changes and continues in the room. In a persistent project, **Keep local edits and leave** disconnects with the local chart intact. In a temporary session, leaving discards unsaved edits. Playback and version history remain local. Incoming edits leave playback running and do not trigger editor sound pack cues.

## Recovery

- After an interrupted connection the guest retries four times. It merges outstanding changes against the last shared chart. The host retains receipts for the last 2,048 accepted proposals to handle lost acknowledgements.
- For hosts with workspace storage and guests with persistent projects, the editor schedules dirty recovery checkpoints at two-second intervals during collaboration. Recovery does not overwrite the saved chart. The most recent guest checkpoint also stores the common chart, the corresponding room and local object IDs, a local fingerprint and a hash of the invitation secret.
- After restarting, restore the recovery copy if offered or open the last matching local project. Enter the original invitation in **File → Multiplayer** and choose **Resume room**. This requires both local copy switches to be enabled and the same live host, file path and local chart fingerprint. If the host process exits, restore the project and create a new room. No invitation secret is persisted.

## Checks

From the repository root, run `node tools/room-directory/worker.test.mjs` with Node 24 for the in-memory SQLite fixture. For the Rust client test, run `node tools/room-directory/local.mjs` in one terminal and `cargo test --locked -p phistudio-app --lib directory_round_trip -- --ignored` in another. The HTTP loopback origin is enabled only in tests.

Run `cargo test --locked -p phistudio-core --lib history::` and `cargo test --locked -p phistudio-app --lib multiplayer`. The room tests use loopback without contacting a public server. To explicitly test external address discovery, run `cargo test --locked -p phistudio-app --lib public_binding -- --ignored`.

To exercise the relay, start `python3 tools/room-relay.py` on loopback and run `cargo test --locked -p phistudio-app --lib relay_joins -- --ignored`.
