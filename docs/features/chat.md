# Chat, groups, and online presence

| | |
| --- | --- |
| Status | **Implemented** — 1:1 chat shipped 2026-12-03; group chat and unified conversations shipped 2026-12-04 |
| Audience | Owner, contributors, reviewers |
| Created | 2026-12-03 |
| Last verified | 2026-12-04 |
| Related | [Architecture](../architecture.md) · [API reference](../api.md) · [Database](../database.md) · [Frontend](../frontend.md) · [Operations](../operations.md) · [Decisions](../decisions.md) · [Project plan](../plan.md) |

> **Implemented.** The repository contains the conversation schema, the legacy direct-message
> migration, the REST endpoints, the SSE hub, the dedicated streaming proxy, and the `/chat`
> page with group creation and a member panel. This document records the implemented design,
> verification, and the deliberate v1 omissions.

## 1. Summary

Chat started as 1:1 messages between accounts. Groups are the next improvement, so direct
messages and groups now share **one conversation model** instead of maintaining two code
paths. Authorization, paging, unread counts, read receipts, and SSE fan-out all operate on a
conversation id and a member list.

The deployment is still one Rust process with SQLite, a SvelteKit same-origin proxy, and
in-memory presence. Chat volume is small (a household or small team), so ordinary HTTP POST
for sends and Server-Sent Events for delivery remain the right trade-off. There is no
WebSocket, no separate message broker, and no end-to-end encryption.

Decisions confirmed with the owner:

- **Unified conversations.** Direct messages and groups use `chat_conversations`,
  `chat_conversation_members`, and `chat_messages`. Existing direct messages were migrated.
- **Member-managed groups.** Every account can create a group. Any member can rename, invite,
  and remove another member. Only the current creator can delete the group. Any member can
  leave. Creator ownership transfers to the earliest-joined remaining member when the creator
  leaves or is removed, so a group cannot be orphaned.
- **New members see history without old unread.** Their read cursor starts at the latest
  message, so joining does not create a backlog of notifications.
- **Read receipts are per member.** Each member has a read cursor; the UI derives who has read
  an own message from the member cursors.
- **Direct deletion is per caller.** "Hapus dari daftar" hides the direct conversation only
  for the caller. The other participant keeps the history, and a new message makes the
  conversation reappear.
- **v1 scope.** Create group, group chat, member list with presence, rename, add/remove,
  leave, creator delete, unread badges, and per-member read detail.

## 2. Goals

- Let every account exchange direct and group text messages with other accounts.
- Show who is online, and "terakhir dilihat" for direct peers who are offline.
- Keep history in SQLite so a reload or reconnect shows missed messages.
- Use one authorization and paging model for direct and group conversations.
- Keep the security boundary in the Rust API, not the frontend.
- Stay within the existing auth, proxy, and UI stack; no new infrastructure service.

## 3. Non-goals (v1)

- Attachments, images, voice notes, link previews, or message editing.
- Typing indicators, delivery queues, push notifications, or sound.
- Public invite links, admin roles beyond the creator, moderation, or blocking.
- Message retention, message deletion, or conversation export.
- End-to-end encryption. Messages are plaintext in SQLite, like notes.
- Multiple API replicas with shared SSE fan-out and presence.
- Global unread badges outside `/chat`.

## 4. Transport

| | Polling + POST | **SSE + POST (chosen)** | WebSocket |
| --- | --- | --- | --- |
| Moving parts | Timer, cursor, POST | EventSource, broadcast channel, POST | Upgrade handshake, frame layer, heartbeat, reconnect |
| Perceived latency | Up to the poll interval | Near-instant push | Near-instant, bidirectional |
| Proxy work | None | Dedicated streaming proxy and buffering/read-timeout tuning | Separate upgrade path and proxy configuration |
| Reconnect | Trivial | Built into `EventSource`, plus cursor catch-up | Manual backoff and resubscribe |
| Presence | Needs heartbeats or polling | Natural from live streams | Natural |
| Fit for text chat | Fallback only | **Best fit** | Unnecessary for one-way push |

SSE + POST keeps the existing cookie session and error model. Client-to-server actions are
ordinary authenticated requests. The delivery layer can be replaced with polling without
changing the schema or REST contract; the page already polls every 15 seconds while the stream
is unavailable.

## 5. Data model

Three tables replace the original `sender_id` / `recipient_id` / `read_at` message rows.

```sql
CREATE TABLE chat_conversations (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL CHECK (kind IN ('direct', 'group')),
    title       TEXT NOT NULL DEFAULT '',   -- group title; '' for direct
    direct_key  TEXT,                       -- '<min_user_id>:<max_user_id>' for direct
    created_by  TEXT NOT NULL REFERENCES users (id),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE UNIQUE INDEX idx_chat_conversations_direct_key
    ON chat_conversations (direct_key) WHERE direct_key IS NOT NULL;

CREATE TABLE chat_conversation_members (
    conversation_id            TEXT NOT NULL
                               REFERENCES chat_conversations (id) ON DELETE CASCADE,
    user_id                    TEXT NOT NULL REFERENCES users (id),
    joined_at                  TEXT NOT NULL,
    last_read_message_id       TEXT,
    last_read_created_at       TEXT,        -- ordering key for the read cursor
    last_read_at               TEXT,        -- server time the cursor advanced
    hidden_at                  TEXT,        -- direct conversations only
    hidden_before_message_id   TEXT,
    hidden_before_created_at   TEXT,
    PRIMARY KEY (conversation_id, user_id)
);

CREATE INDEX idx_chat_members_user
    ON chat_conversation_members (user_id, conversation_id);

CREATE TABLE chat_messages (
    id              TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES chat_conversations (id) ON DELETE CASCADE,
    sender_id       TEXT NOT NULL REFERENCES users (id),
    body            TEXT NOT NULL,
    created_at      TEXT NOT NULL
);

CREATE INDEX idx_chat_messages_conversation
    ON chat_messages (conversation_id, created_at, id);
CREATE INDEX idx_chat_messages_sender
    ON chat_messages (sender_id, created_at DESC);
```

Rules:

- **Ordering is always `(created_at ASC, id ASC)`.** Message ids are UUIDs; timestamps are
  RFC3339 UTC with milliseconds. The id breaks ties when two messages share a timestamp.
- **Direct conversations are canonical.** `direct_key = min(a, b) + ":" + max(a, b)`, protected
  by a partial unique index. `POST /conversations/direct` is get-or-create and race-safe.
- **Read cursor.** A member has read message `m` when
  `(m.created_at, m.id) <= (last_read_created_at, last_read_message_id)`. The cursor only
  advances; a stale read returns `204` without updating or broadcasting.
- **Unread count** counts messages in the conversation whose sender is not the caller and
  whose position is after the caller's cursor.
- **New member.** The cursor is initialized to the latest message at join time. History is
  visible but not unread.
- **Hidden direct conversation.** Hiding sets `hidden_at` plus the latest message cursor. The
  list includes the conversation again only when a newer message exists. `start_direct` and
  opening the detail clear the hidden fields for the caller.
- **Read-by is derived, not stored per message.** `ConversationDetail.members` carries every
  member cursor; the client compares each own message against each cursor. No per-message read
  rows and no fan-out on every read.

Bodies are trimmed, non-empty, and at most 4,000 characters. Group titles are trimmed,
non-empty, and at most 80 characters. A group has at most 50 members, including the creator.
The API accepts at most 50 invite ids per request. Paging defaults to 50 and caps at 100.

## 6. Permissions

| Action | Who |
| --- | --- |
| Create a group | Any active account; must include 1–49 other active accounts |
| Start a direct chat | Any active account; peer must be active and not self |
| Read/send in a conversation | Current member only; non-members get `404` |
| Rename a group | Any current member |
| Invite members | Any current member |
| Remove another member | Any current member |
| Leave | Any current member, via `DELETE .../members/{self}` |
| Delete a group | Current creator only (`403` for other members) |
| Hide a direct chat | Either participant, for themselves only |

Creator transfer happens inside the same transaction as the removal: if the departing member
is `created_by`, the earliest-joined remaining member (tie broken by user id) becomes the
creator. If the last member leaves, the conversation row is deleted and its messages cascade.
A removed member immediately loses access, but the messages remain for the group.

## 7. API

All routes require a valid session. Responses are camelCase and errors use
`{ "error": "..." }`. Authorization is per conversation; a non-member receives `404` so the
API does not reveal whether the conversation exists.

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/api/chat/users` | Active accounts except the caller, with `online` |
| `GET` | `/api/chat/conversations` | Caller's groups and visible direct conversations |
| `POST` | `/api/chat/conversations` | Create a group `{ title, memberIds }` → `201` detail |
| `POST` | `/api/chat/conversations/direct` | Get-or-create a direct conversation `{ userId }` |
| `GET` | `/api/chat/conversations/{id}` | Detail with members and read cursors |
| `PATCH` | `/api/chat/conversations/{id}` | Rename a group `{ title }` |
| `DELETE` | `/api/chat/conversations/{id}` | Hide a direct chat; delete a group (creator) |
| `GET` | `/api/chat/conversations/{id}/messages` | Paged history or catch-up |
| `POST` | `/api/chat/conversations/{id}/messages` | Send `{ body }` → `201` message |
| `POST` | `/api/chat/conversations/{id}/read` | Advance the cursor `{ upToMessageId }` |
| `POST` | `/api/chat/conversations/{id}/members` | Invite `{ userIds }` |
| `DELETE` | `/api/chat/conversations/{id}/members/{userId}` | Remove another member or leave |
| `GET` | `/api/chat/events` | SSE: presence, messages, reads, conversation changes |

Paging:

- `before` returns messages older than the cursor, still in oldest → newest order.
- `after` returns messages newer than the cursor, oldest → newest.
- `before` and `after` are mutually exclusive (`400`). The cursor must belong to the
  conversation (`404` otherwise). `limit` is 1–100 and defaults to 50.
- Initial load without a cursor returns the newest page.

Sending returns the stored message so the sender can reconcile an optimistic bubble. The same
message is broadcast to every member over SSE. Invalid direct operations (rename, invite,
remove) return `400`. Deleting a group as a non-creator returns `403`.

## 8. SSE and presence

### 8.1 Hub

`ChatHub` holds a bounded `tokio::sync::broadcast` channel (capacity 256) and an in-memory
connection count per account. Every event carries an audience:

- `All` for presence.
- A specific user list for messages, reads, and conversation changes.

`GET /api/chat/events` authenticates with the normal middleware, registers the connection,
and streams:

| Event | Audience | Data |
| --- | --- | --- |
| `ready` | subscriber | `{ onlineUserIds, lastSeen }` |
| `presence` | all | `{ userId, online, lastSeenAt }` |
| `message` | conversation members | `ChatMessage`; SSE id is the message id |
| `read` | conversation members | `{ conversationId, userId, lastReadMessageId, lastReadCreatedAt, readAt }` |
| `conversation_upsert` | affected members | `{ conversationId }` |
| `conversation_removed` | affected members | `{ conversationId }` |
| `resync` | subscriber | `{}` — the subscriber fell behind; refetch |
| `unauthorized` | subscriber | `{}` — session expired; stream closes |

- Keep-alive comments are sent every 20 seconds; the session is rechecked on the same tick.
- A lagged subscriber receives `resync` instead of a replay. There is no `Last-Event-ID`
  replay; the database is the source of truth and the client catches up with `after`.
- A group message computes the audience from the member list at send time.
- Read broadcasts happen only when the cursor actually advances.
- Creating, renaming, inviting, or removing broadcasts `conversation_upsert` to current
  members. A removed member receives `conversation_removed`. Deleting a group notifies all
  members before the row is deleted. Hiding a direct chat notifies only the caller.
- Presence is per API process and starts empty after a restart. `users.last_seen_at` is the
  only presence data that survives.

### 8.2 Proxy

The generic SvelteKit proxy aborts at 15 seconds, so chat uses
`frontend/src/routes/api/chat/events/+server.ts`, which streams the upstream body without a
timeout, forwards the cookie, and aborts upstream on client disconnect. The response sets
`Cache-Control: no-cache, no-transform` and `X-Accel-Buffering: no`. Reverse proxies must
disable buffering and use a read timeout above 20 seconds. Details are in
[Operations §5.6](../operations.md#56-chat-sse-through-a-reverse-proxy).

## 9. Frontend

- **Route:** `/chat`. Desktop shows the conversation list and thread side by side; mobile
  shows list → thread with a back button.
- **Selection:** `?conversation=<id>`. The older `?with=<userId>` form remains a compatibility
  alias that calls `startDirect` and rewrites the URL.
- **List:** separate **Grup** and **Langsung** sections, last-message preview (with sender name
  in groups), relative time, unread badge, and online indicators.
- **New chat:** a modal with **Grup** and **Langsung** tabs. Group mode takes a title and a
  searchable member checklist; direct mode picks one account.
- **Member panel:** member list with online state and a **Pembuat** badge; rename, add,
  leave, and creator-only delete. Remove/leave/delete use a confirmation dialog.
- **Sending:** optimistic bubble with a temporary id, reconciled with both the `201` response
  and the SSE echo by message id. On failure the optimistic row is removed and the draft is
  restored.
- **Reading:** when the thread is open and visible, a 400 ms debounce posts the newest message
  id. Read/visibility/focus changes re-queue it. The selected conversation's unread count drops
  to zero locally.
- **Read-by:** direct conversations show `Dibaca` or `Terkirim`; groups show `Dibaca N` on own
  messages and expand to the reader display names.
- **Groups:** sender names appear above a bubble when the sender changes. Participant changes,
  renames, and creator transfer arrive through `conversation_upsert` and refresh the detail.
- **Direct hide:** "Hapus dari daftar" explains that the chat is hidden only for the caller and
  returns when a new message arrives.
- **Reconnect:** `EventSource` reconnects automatically. On `ready`/`resync`, the page refetches
  the list and the active detail and catches up with `after`, paging until a short page. A
  15-second poll does the same while the stream is down; the UI shows `Live`, `Menyambung`, or
  `Polling`.
- **Polling fallback:** if SSE is blocked, messages still arrive within the poll interval;
  presence is refreshed by the conversation/detail refetch.
- **A11y:** the thread is a labelled `role="log"` / `aria-live="polite"` region; online state
  is not color-only; the composer is labeled; Escape closes dialogs and the member panel.
- **Plaintext notice:** the list footer and empty thread state say that messages are stored as
  plaintext in SQLite and are not end-to-end encrypted.

## 10. Security and privacy

- **API authorization.** Every conversation-scoped route calls `require_member`; the caller's
  id comes from the session, never from the request. Cross-account ids return `404`.
- **No owner override.** The owner has no access to member conversations.
- **Group membership.** Any member can change the group; only the creator can delete it.
  Removing a member is an explicit action with confirmation in the UI.
- **SSE privacy.** Audiences are computed from the member list at action time. A user who
  leaves or is removed stops receiving group events and gets `404` on REST routes.
- **XSS.** Svelte escapes interpolated text; message bodies render as text only. There is no
  `{@html}` and no link auto-detection.
- **Input limits.** Body/title lengths, member caps, invite batch caps, and paging limits keep
  queries bounded.
- **Plaintext at rest.** Anyone with the SQLite file can read message bodies and group titles.
  The vault key does not cover chat.
- **Presence privacy.** Every authenticated account can see which accounts are online. The API
  exposes only display name, username, and online state; exact `lastSeenAt` is shown only for
  direct peers.
- **Logs.** Do not log message bodies, group titles, display names, or full request payloads.
- **Throttling.** There is still no per-user send throttle; adding one is a follow-up hardening
  step. [ADR-009](../decisions.md#adr-009--login-throttling-plus-optional-turnstile) is the
  precedent for the limiter shape.

## 11. Migration from direct-only messages

`migrate_chat_conversations` runs from `ensure_schema` and detects the table shape:

1. No `chat_messages` table → return.
2. Has `conversation_id` → ensure indexes and return (idempotent startup).
3. Has `recipient_id` but no `conversation_id` → rebuild.
4. Neither → fail startup with a clear error.

The rebuild runs in one transaction, which matters because SQLite DDL is transactional:

1. Count the old rows.
2. Create the final `chat_messages` shape under a temporary name.
3. Read distinct canonical sender/recipient pairs and create one `direct` conversation per
   pair with `direct_key`, earliest sender as creator, and the earliest message time.
4. Insert both membership rows and derive each member's cursor from the newest message
   **received** by that member with `read_at IS NOT NULL`.
5. Copy messages preserving id, sender, body, and `created_at`.
6. Verify the copied count equals the old count; otherwise roll back with an error.
7. Drop the old table, rename the new one, create indexes, commit.

A second startup sees `conversation_id` and only ensures indexes. Migration is forward-only;
take a SQLite backup before deploying. See [Operations §7](../operations.md#7-backup-and-restore).

## 12. Failure modes

| Failure | Behavior | Mitigation |
| --- | --- | --- |
| SSE drops | `EventSource` retries; the UI shows `Menyambung` | Refetch list/detail and catch up with `after` |
| Proxy kills idle stream | Stream ends after the timeout | 20 s keep-alive; dedicated proxy without the 15 s abort |
| Proxy buffers stream | Messages arrive in bursts or not at all | `no-transform`, `X-Accel-Buffering: no`, `proxy_buffering off` |
| Slow SSE subscriber | Broadcast buffer overflows | `resync` event; client refetches instead of replaying |
| API restart | Streams close and presence resets; sessions survive | Automatic reconnect; history catch-up; `last_seen_at` persists |
| Duplicate delivery | Same message arrives in the POST response and SSE | Deduplicate/merge by message id |
| Concurrent direct start | Two callers race to create the same pair | Partial unique `direct_key` index; insert-or-ignore + reselect |
| Creator leaves or is removed | Group would have no owner | Transfer to earliest-joined remaining member; delete when empty |
| Legacy migration fails | Startup returns an error and rolls back | Row-count check, single transaction, backup first |
| Database locked | Send/read returns `500` | Existing 5 s busy timeout; low write volume |
| Member removed while reading | Detail/read/send return `404` | UI clears selection on `conversation_removed` |

## 13. Verification performed (2026-12-04)

Automated:

- `cargo test` — **58 tests pass**: 44 unit tests, 13 HTTP integration tests in
  `backend/tests/api.rs`, and 1 legacy-migration test in `backend/tests/chat_migration.rs`.
- The integration suite covers create group, rename, invite, read cursors/read-by, removal,
  creator transfer, creator-only delete, removed-member `404`, direct get-or-create and hide,
  new-message resurfacing, paging, validation limits, and SSE `ready`/presence.
- The migration test builds a legacy direct-message database, starts the real `db::connect`,
  asserts conversation/member/message preservation and cursor reconstruction, then starts a
  second time to prove idempotence.
- `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` — clean.
- `npm run check` — 0 errors, 0 warnings; `npm run build` — succeeds.

Manual acceptance still required (not yet recorded as passed): three browsers/accounts for
group create/invite/rename/remove/leave, creator transfer, per-member read detail, direct hide
and resurfacing, SSE restart/catch-up, mobile list → thread → back, and the member panel.
The earlier 1:1 two-browser acceptance run was also never recorded; automated coverage is the
contract that has been verified.

## 14. Phased rollout

| Phase | Deliverable | Status |
| --- | --- | --- |
| 1. Unified schema | Three conversation tables, indexes, `direct_key`, idempotent legacy migration | Delivered 2026-12-04 |
| 2. Backend API | Conversation handlers, membership authorization, read cursors, hidden DMs, creator transfer | Delivered 2026-12-04 |
| 3. SSE | Conversation audiences, `message`/`read` payloads, upsert/remove events | Delivered 2026-12-04 |
| 4. Frontend | Conversation-keyed page, group modal, member panel, read-by, DM hide | Delivered 2026-12-04 |
| 5. Hardening | Tests, clippy/fmt, type check, docs; send throttle still deferred | Delivered except the optional throttle |

Backend and frontend must deploy together: the old frontend calls removed routes and expects
`recipientId` in message payloads.

## 15. Deferred items

- Per-user send throttle (for example 20 messages/minute).
- Message edit/delete and retention policy; conversation export/import.
- Attachments, link previews, typing indicators, and delivery states.
- Group avatars, public invite links, and roles beyond creator.
- Mute, notifications, and a global unread badge outside `/chat`.
- Conversation search and pagination of the conversation list.
- Per-message read rows (current design derives read-by from cursors).
- End-to-end encryption, key rotation, or per-conversation keys.
- Offline-dot debounce; the UI can flicker during a reconnect.
- Multiple API replicas with shared pub/sub and presence.

## 16. Related documents

- [Architecture](../architecture.md) — topology, authorization, and the single-process constraint.
- [API reference](../api.md#12-chat) — endpoint contracts and payloads.
- [Database](../database.md) — schema, indexes, cascades, and migration.
- [Frontend](../frontend.md#13-chat-chat) — route, components, and client behavior.
- [Operations](../operations.md) — proxy timeouts, backup, and deployment.
- [Decisions](../decisions.md) — ADR-012 (unified conversations), ADR-013 (read cursors),
  ADR-011 (SSE/presence, model superseded), ADR-010 (per-account data), ADR-009 (login throttle).
- [Project plan](../plan.md) — where this work sits relative to current work.
