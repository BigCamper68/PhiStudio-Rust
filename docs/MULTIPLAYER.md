# Multiplayer

Use **File → Multiplayer** on the same PhiStudio build. One editor hosts up to five guests. The host needs to stay open and reachable over IPv4 on a shared LAN or VPN. There is no central server or account.

1. Open a copy of the project on each device so the music, images and other external assets are available locally. Save local work before joining.
2. On the host, enter a player name, choose **Create room**, then **Copy invitation**. Share it privately. Everyone with the invitation and network access can read and modify the whole chart, including embedded data and shader sources.
3. Guests enter a name, paste the invitation and choose **Join room**. The host chart replaces the guest's open chart as an unsaved edit. Saving writes to that guest's current project. Use a separate copy to keep the original.
4. Close the window to edit. Reopen it to see participants, line numbers, beat positions and the host revision. Before leaving, let the host confirm any outstanding changes. Use **Leave room** or **Close room** to disconnect. Opening Projects or replacing the document also disconnects.

The invitation contains an address, port and random secret. If the automatically selected address is unreachable, substitute the host's reachable LAN or VPN IPv4 address, retaining the port and secret. Check Wi-Fi client isolation and local firewall settings. Closing the room invalidates the invite. A new room generates a new secret.

## Editing and recovery

The host orders changes. Each guest exchanges a full initial chart and then polls for changes approximately every 180 ms. An update can group several fast edits into one undo step. Undo and Redo change the shared chart, including when undoing another participant's edits. To undo the initial import, leave the room first. Save, recovery, version history, resource files, project settings and playback remain local.

Non-overlapping changes and concurrent note appends can merge automatically. Ambiguous changes such as competing edits to one note or deletion against an edit can disconnect the guest. The guest keeps their current chart in the editor. Save or export a copy before rejoining and reconcile any missing work with the host. An interrupted connection can leave the last edit unconfirmed. There is no offline replay.

## Implementation and limits

- PhiStudio uses its own TCP protocol. Invitations do not work with RPE Next servers. The listener binds all IPv4 interfaces on an ephemeral port. Each connection derives separate directional keys from the invitation secret and fresh challenges using HMAC-SHA256. Frames use ChaCha20-Poly1305 with sequential nonces. Player names are self-reported.
- The initial chart and each message must fit a 16 MiB encrypted frame. Chart patches use the editor's existing validation and history machinery. Import-only conversions do not run on editable trees. The network workers compare snapshots and prepare deltas. Only the matching live editor revision can accept them.
- Remote edits wait during gestures, text entry and modal workflows. Long pauses and suspending a mobile device can time out a connection.
- Run `cargo test --locked -p phistudio-core --lib collaboration` and `cargo test --locked -p phistudio-app --lib multiplayer` for the core and loopback tests.
