# Architecture

DeskNest is a single Windows process. The tray keeps it alive even with zero fences. An open window is a view of part of the layout. Closing a view and deleting a directory must remain separate operations.

~~~mermaid
flowchart LR
    Shell["Explorer and Win32"] --> Host["Hidden host and event hooks"]
    Host -->|bounded events| App["GPUI App and shared State"]
    App --> Fence["Fence windows"]
    App --> Panels["Settings, search, menus and confirmations"]
    Fence -->|current directory| IO["Directory watch and enumeration"]
    IO -->|changed| Fence
    App --> Layout["Layout and storage policy"]
    Panels -->|optional local IPC| Everything
    Everything -->|WM_COPYDATA| Host
~~~

Use the [task map](AGENTS.md#find-the-change) to find implementation files. The decisions below explain which assumptions must survive a change.

## Ownership and commit points

A fence has a stable numeric ID, a persisted root and an ephemeral browsing directory. Its display name is independent of its disk name. A mapping wins over the ordinary root. Otherwise the directory is `<storage>\<id>`. Missing `storage` in older layouts means `<profile>\Storage`. If a custom drive goes offline, never start a second collection under the default path.

| Operation | Commit point | Failure behavior |
| --- | --- | --- |
| Create an ordinary fence | Save a candidate layout after reserving a fresh directory | Skip occupied IDs. On save failure, attempt to remove only the newly created empty directory. |
| Remove a fence | Save the latest layout minus that ID before closing its window | Preserve the window on failure. Render callbacks need the old spec until close completes. Never delete file contents. |
| Reorder within a directory | Persist the order as paths | Disk names remain unchanged. Disable sorting by drag while filtering. |
| Move to another directory | Recheck the confirmed destination and move each item individually | No overwrite flag. Partial success is possible. Cross-volume file moves can leave a source copy. |
| Change ordinary storage | Save the new layout after verified staging | Keep both copies until the backup points to the new root. |

[Layout persistence](src/store.rs) writes and syncs a sibling temporary file, preserves the old JSON and publishes by replacement. Identical bytes do not rotate the backup. Frequent cosmetic changes share a delayed save. Operations that change ownership or remove windows must handle a failed save immediately. A malformed layout must never be silently replaced by a fresh one.

### Storage migration

[Migration](src/migration.rs) owns the move lock. It excludes new moves and changes to the set of managed roots while staging. Only current ordinary fences participate. An inaccessible mapping blocks the overlap check. Verify an empty destination, reject unsafe links and preserve the original tree until commit.

1. Copy without replacement, verify contents and record file identities. A failure can leave a partial destination.
2. Reconcile the staged set with the latest layout, rewrite affected sort paths and save. This is the point at which the active root changes.
3. Checkpoint the new layout to the backup. A failed checkpoint leaves all sources in place.
4. Clean up only proven copies. Recheck identities and bytes under lock. Mark the verified source handle for deletion. Leave changed files and unverified streams intact. Remove directories only when empty.

There is no transactional rollback of arbitrary file moves. See [recovery guidance](docs/USER_GUIDE.md#storage-and-recovery).

## Windows and the UI thread

[GPUI Kit 1.0.0](https://docs.rs/gpui-kit/1.0.0/) selects [GPUI 0.3.0](https://docs.rs/gpui/0.3.0/) through `gpui-pre`. Each fence has a native tool window and its own graphics buffers. This allows independent movement, hit testing, resizing, folding and file drops. Positions are physical screen coordinates. Saved dimensions are logical outer sizes. Keep conversion at the Win32 boundary.

- **Desktop order.** [The desktop layer](src/native/desktop_layer.rs) observes foreground and Explorer reorder events. Either may arrive first. Coalesce notifications, recheck for a bounded time and preserve adjacency across fences. If ordinary placement fails and the active desktop still covers a fence, a temporary topmost fallback requires an active foreground hook. Demote before restoring ordinary window order. Explorer host classes are implementation details. Rebind hooks and tray state after Explorer restarts.
- **Reentrancy.** Shell extensions can pump window messages while GPUI still holds a mutable app borrow. Deferring within the same callback cycle can still reenter the app. [Open and reveal](src/shell.rs) use short-lived, concurrency-limited STA threads. Native callbacks enqueue events. Confirmations use GPUI windows.
- **Input.** GPUI may retain the last client coordinates after a mouse leave. A single pointer owner invalidates the old and new fences. A delayed leave must never clear a newer owner. Selection and hover are independent.
- **Lifetime.** A second normal process uses the existing instance. The hidden host receives tray and IPC messages. The last fence can disappear while the process remains available. Tray initialization retries are bounded. Startup registration derives from the running executable and rechecks an existing command before replacing it.

## Rendering and background work

- One expanded fence watches its current directory. Start the first scan after the watcher reports readiness. A bounded signal coalesces changes. Folding, navigating or releasing the fence cancels old work and signals the native wait to stop.
- Directory enumeration and sorting run off the UI thread. A uniform list virtualizes rows. Metadata still scales with the directory size. GPUI measures row zero separately, so cache budgeting must account for it even when scrolled away.
- Load visible icons first, then warm adjacent rows. Ordinary document types can share textures. Preserve file identity for shortcuts, executables and folders. A changed directory or physical icon size invalidates late results. Eviction must release GPUI image resources.
- Shell images use straight BGRA for the D3D11 sprite blend. Premultiply only while resampling. Request physical pixels for the current DPI. Leave enough room for the native resize hit area beside the scrollbar.
- Fence windows avoid activation. Ordinary wheel traffic can fall below GPUI's sustained-input threshold. Only fences disable the inactive 30 FPS limit. Power and thermal limits still apply. An idle fence needs no animation loop.

## Search boundary

A fence filter operates on the current directory. Global search uses [Everything IPC](https://www.voidtools.com/support/everything/sdk/ipc/) and requires a running external client. The panel debounces requests, caps results at 200 and rejects stale replies. Validate offsets, lengths and UTF-16 termination before using a reply. Keep the IPC v1 wire fields 32-bit on x64. A missing or stalled client must leave other fences usable.
