# Multiplayer

Use the same PhiStudio build on all devices. One open editor hosts up to five guests. PhiStudio runs no central room service and requires no account. The PSM2 protocol is incompatible with PSM1 invitations and RPE Next servers.

## Start and join

1. Open a project, choose **File → Multiplayer**, enter a player name and select **Create room**. To change the network mode first, expand **Connection settings**.
2. Use **Copy invitation** and share the complete text privately. All holders can read the chart and its referenced media and edit the chart, including embedded data and shader sources. Player names are self-reported.
3. Guests choose **Join room** on the Projects screen or **File → Multiplayer** in the editor. Save any local work, enter a name, paste the invitation and select **Join room**. Review the title, available cover preview and total media size before accepting **Download a new project**.
4. Close the window to edit. Reopen it for participant names, lines, beats, confirmation status and host revision. Wait for the host to confirm changes before leaving. Returning to Projects or replacing the document disconnects the editor.

Managed storage creates a new local project for each fresh join. The initial download is saved there. Use Save for subsequent edits. A standalone desktop editor without workspace storage keeps the original chart-only flow with local assets. Use a copy of the project in that mode.

## Connections

- **Direct TCP** defaults to a local IPv4 address and an automatic port. For public access enter a reachable IPv4 address and a fixed port. Forward that TCP port to the host on the router, or enter the router's private IPv4 address to request an optional NAT-PMP lease. The editor renews the lease and requests removal on close. A mapping on the local router cannot open an upstream carrier NAT.
- **IPv6** uses a TCP listener. Set a reachable IPv6 address if automatic selection shows loopback or the wrong interface. Both devices need IPv6 connectivity and the firewall must permit the port. No external address service is used in direct modes.
- **Internet P2P** uses QUIC over UDP. Both participants query [Cloudflare STUN](https://developers.cloudflare.com/realtime/turn/faq/) at `stun.cloudflare.com:3478` from the same socket used for the peer connection. This reveals the public endpoint to STUN. Chart data and files travel between the editors. The invitation includes the host's public UDP address and the room certificate. If the connection stalls, the guest should immediately copy the return address shown during connection and send it to the host. The host pastes it into the room window and presses **Connect to guest** to send a UDP probe. The client continues trying for up to a minute.

The invitation exchange provides signaling. There is no TURN fallback. UDP blocking, endpoint-dependent NAT, changing public addresses and inbound filtering can prevent a connection. Try reachable IPv6 or a public IPv4 port, or swap hosts. Use the complete copied invitation, including the certificate for P2P.

## Files and editing

The host snapshots media references at room creation. The inventory includes supported audio, images, fonts and shader files referenced by the document or project options. Assets are copied into a private staging directory. Files added or replaced later require a new room and fresh join. Each guest downloads independently before entering the editing loop. Media uses binary blocks of up to 1 MiB, resumable offsets and a SHA-256 cache. The receiver verifies each staged file before exposing the new project. Limits are 128 MiB per file, 512 MiB total and 1,024 entries. The initial chart and each editing message must fit a 16 MiB encrypted frame.

The host orders proposals. Each connection keeps an object table outside RPE JSON. Single native note and supported event/BPM edits use history operations, with IDs retained over insertion and deletion. Complex transactions, newly created containers and history navigation fall back to validated JSON patches. Structural changes can rebuild the table. The chart is still cloned on revision changes for validation and recovery. Each guest polls about every 180 ms. Gestures and modal workflows can delay incoming edits.

Each received batch is an undo step. Undo and Redo change the shared chart, including edits made by other participants. Conflicting edits can disconnect a guest. Save or export the local result before resolving a conflict. Playback and version history remain local.

## Recovery

- After an interrupted connection the guest retries four times. It merges outstanding changes against the last shared chart. The host retains receipts for the last 2,048 accepted proposals to handle lost acknowledgements.
- With workspace storage, the editor schedules dirty recovery checkpoints at two-second intervals during collaboration. Recovery does not overwrite the saved chart. The most recent guest checkpoint also stores the common chart, a local fingerprint and a hash of the invitation secret.
- After restarting, restore the recovery copy if offered or open the last matching local project. Enter the original invitation in **File → Multiplayer** and choose **Resume room**. This requires the same live host, file path and local chart fingerprint. If the host process exits, restore the project and create a new room. No invitation secret is persisted.

## Checks

Run `cargo test --locked -p phistudio-core --lib collaboration` and `cargo test --locked -p phistudio-app --lib multiplayer`. The room tests use loopback without contacting a public server. To explicitly test external address discovery, run `cargo test --locked -p phistudio-app --lib public_binding -- --ignored`.
