# AI assistant and personal agents — feature plan

| | |
| --- | --- |
| Status | **Phase 1 + 2 + 3 implemented** — backend config, provider chain, conversations, streaming, usage, quota, agents, and reminders are live behind `AI_ENABLED`; the `/ai` assistant, agents, reminders, and owner usage panel ship in the UI |
| Audience | Owner, contributors, reviewers |
| Created | 2026-12-07 |
| Last verified | 2026-12-07 |
| Related | [Architecture](../architecture.md) · [API reference](../api.md) · [Database](../database.md) · [Frontend](../frontend.md) · [Operations](../operations.md) · [Decisions](../decisions.md) · [Project plan](../plan.md) · [Chat](chat.md) |

> **Implemented through Phase 3.** This document proposes an owner-only AI assistant with
> persistent conversations, optional user-defined agents, reminders, a **multi-provider
> fallback chain**, and per-provider usage cost accounting. Phases 1–3 are implemented as of
> 2026-12-07: backend, the `/ai` UI, agents, reminders, and the owner usage panel. The feature
> is restricted to the owner account as of 2026-12-15. Phase 4 lists deferred improvements.
> Section 15 records the scope confirmed with the owner on 2026-12-07.

## 1. Summary

The owner account gets a private assistant; member accounts cannot use it. Every `/api/ai*`
route returns `403` for a non-owner, and the frontend redirects non-owners away from `/ai*`
and hides the navigation entry. The owner can:

- **Chat with the assistant** the same way they would with a general AI chat product.
- **Keep the conversation** — history is stored in SQLite, so the next day (or after a
  restart, or on another device) the user opens the same thread and continues where they
  stopped.
- **Keep several conversations** instead of one endless thread.
- **Create agents** — named assistants with their own instructions, for example a "Reminder"
  agent that tracks activities and mentions them the next time the user chats with it.
- **Create reminders** tied to an agent (or to the default assistant), such as "call the bank
  every Monday" or "submit the invoice report tomorrow at 09:00".

The feature is **off by default** and is enabled through configuration (`AI_ENABLED`). The API
calls one or more **AI providers** through an ordered fallback chain. The first provider is
tried first; when it errors, times out, or reports an exhausted account limit, the next
provider is tried before the request fails. Two protocols are supported behind one interface:

| Protocol | Wire shape | Example |
| --- | --- | --- |
| `openai` | `POST {base}/chat/completions`, `Authorization: Bearer <key>` | Sumopod at `https://ai.sumopod.com/v1` |
| `anthropic` | `POST {base}/v1/messages`, `x-api-key: <key>`, `anthropic-version` | DeepSeek at `https://api.deepseek.com/anthropic` |

The chain is configuration, not code: the owner can put Sumopod first and DeepSeek second,
swap the order, disable one, or add another compatible provider without a code change.

Every provider call is recorded in an append-only usage log with provider, model, token
counts, and **computed cost in that provider's billing currency**. The owner can see the
aggregate spend; each user can see their own.

The assistant is isolated per account: conversations, agents, reminders, custom instructions,
and quota belong to one `user_id`. Access is restricted to `is_owner = 1` at the router level;
records remain scoped by `user_id` so the queries stay sound if more owners are ever created.
Provider API keys never reach the browser.

## 2. Goals

- One private assistant for the owner, with persistent history; member accounts receive `403`
  and cannot access AI data.
- Resume a conversation days later with enough context to be useful.
- Stream responses so a long answer does not feel stuck.
- Let users define agents as reusable instructions (tone, role, task) without code.
- Let users define one-off and recurring reminders, and surface due reminders in the assistant.
- **Enable or disable the feature, and each provider, from configuration alone.**
- **Fail over across providers on error, timeout, or exhausted provider limit.**
- **Record usage and cost per provider/model for every completed call, plus failed attempts.**
- Keep the operational footprint the same: one Rust process, SQLite, no new service.
- Hard per-user limits so a runaway prompt or an abusive account cannot create an unbounded
  provider bill.

## 3. Non-goals (v1)

- Autonomous background agents that call the model on a schedule without the user present.
- Tool/function calling, browsing, code execution, or access to the user's notes/vault.
  (Vault secrets must never be sent to a provider.)
- Cross-user assistants, shared agents, or public assistant links.
- End-to-end encryption. Conversations are plaintext in SQLite, like chat and notes, and are
  sent to the configured provider to generate a reply.
- Voice input/output, image input, file upload, or attachments.
- Web Push, email, Telegram, or SMS delivery. v1 reminders are in-app.
- A model picker in the UI. The server owns the provider/model list.
- Fine-tuning, embeddings, vector search, or a separate RAG store.
- Automatic reconciliation against provider invoices. Cost is computed from configured
  per-token prices and provider-reported token counts; it is an estimate for monitoring, not
  an accounting record.

## 4. Architecture and transport

```
Browser (SvelteKit /ai)
   │  fetch POST /api/ai/...            (cookie session)
   ▼
SvelteKit server proxy                 (streaming route for the answer)
   │  HTTP + JSON / text/event-stream
   ▼
Rust API ──► SQLite (conversations, messages, agents, reminders, usage)
   │
   └─► Provider router (ordered chain)
        1. sumopod   protocol=openai     https://ai.sumopod.com/v1
        2. deepseek  protocol=anthropic  https://api.deepseek.com/anthropic
        3. …         (disabled / not configured)
```

Decisions reflected in this plan:

- **Server-side provider calls.** The browser never sees provider keys; it only sees our API.
- **Two protocol adapters, one internal request model.** The rest of the code composes a
  provider-neutral `ChatRequest { system, messages, max_tokens }`; the adapter maps it to
  OpenAI Chat Completions or Anthropic Messages and maps the stream back to internal delta
  events. Tests use stub providers for both protocols.
- **Configuration-defined chain.** `AI_PROVIDERS` is an ordered JSON array. Array order is
  priority. Each provider has `enabled`, so a provider can be taken out of rotation without
  deleting its secret or reordering the file.
- **Streaming over POST + SSE.** `EventSource` cannot send a POST body, so the browser uses
  `fetch` and reads the response body as an SSE stream. This avoids a second round-trip for
  the user message and matches the providers' own streaming APIs.
- **Dedicated SvelteKit proxy route** for the streaming endpoint, because the generic
  `/api/[...path]` proxy has a 15-second timeout and buffers JSON responses.
- **No new infrastructure.** Everything is in-process, consistent with ADR-011.

### 4.1 Provider chain and fallback

`AI_PROVIDERS` is validated at startup into an ordered list. Providers with `enabled=false`
are skipped. For each chat request:

1. Build the provider-neutral request once (section 6).
2. Iterate over the enabled providers in order. For each attempt, open the stream and wait
   for the HTTP response and the **first content delta**, bounded by
   `AI_FIRST_TOKEN_TIMEOUT_SECONDS`.
3. **Commit to a provider when the first content delta arrives.** From that point the answer
   is streamed and the provider is not switched mid-answer.
4. If an attempt fails before the first token, record a failed usage attempt and try the next
   provider. If all providers fail, return `502 provider_error` (or `504 provider_timeout` when
   every attempt timed out).
5. If the provider fails **after** the first token, keep the partial answer, mark the message
   `failed`, and let the user retry. Retry starts the chain again from the top.

Fallback triggers:

| Condition | Fall back? |
| --- | --- |
| DNS, connection refused, TLS error | Yes |
| Connect timeout or first-token timeout | Yes |
| HTTP 401, 402, 403 (auth, billing, quota), 429 (rate/provider limit) | Yes |
| HTTP 404 (wrong model or path), 408, 409, 425 | Yes |
| HTTP 5xx | Yes |
| HTTP 400, 413, 422 (our request is invalid) | No — fail fast and log, retrying hides a bug |
| Provider-specific "insufficient balance" / "quota exceeded" body on a 4xx | Yes |
| Stream ends with no content and no stop event | Yes, if nothing was sent to the client |
| Stream breaks after content was sent | No — save partial, mark failed, user retries |

Rules and limits:

- Provider attempts form a single request budget: total wall clock must stay under
  `AI_REQUEST_TIMEOUT_SECONDS`. A provider that consumed the budget leaves nothing for later
  providers.
- Only one assistant message is created per send. Attempts do not create duplicate messages;
  each attempt appends to `ai_usage_events` with its attempt index and outcome.
- A successful attempt stores `provider_id` and `model` on the assistant message, so the UI and
  the usage log remain consistent even if the chain changes later.
- No mid-stream provider switching. Splicing two models' text into one answer produces
  inconsistent output and double billing without a usable boundary.
- v1 tries providers sequentially, not in parallel: parallel fan-out multiplies cost and
  complicates which answer to keep. A circuit breaker (skip a provider for 60 s after three
  consecutive connection failures) is a phase 2 optimization, not required for correctness.

### 4.2 Response streaming contract

`POST /api/ai/conversations/{id}/messages` responds with `Content-Type: text/event-stream`:

```
event: meta
data: {"userMessageId":"...","assistantMessageId":"...","providerId":"sumopod","model":"..."}

event: delta
data: {"text":"Halo"}

event: delta
data: {"text":", ada yang bisa saya bantu?"}

event: done
data: {"message":{"id":"...","providerId":"sumopod","model":"...","content":"Halo, ada yang bisa saya bantu?","promptTokens":812,"completionTokens":24}}
```

- The user message is persisted **before** the provider call. The assistant message is created
  with `status = 'pending'` and updated as the stream progresses.
- The server checkpoints the partial text to SQLite every ~1 second (or every ~500 chars), so
  a dropped connection still leaves a readable partial answer.
- On failure, the assistant message becomes `status = 'failed'` with a safe `error` code; the
  partial text is kept and the UI offers **Retry**.
- Only one assistant completion may be in flight per conversation. A new send is rejected with
  `409 completion_in_progress` while the previous assistant message is still `pending`.
- The `meta` event is emitted once the provider chain has committed to a provider, so it
  already includes `providerId` and `model` along with the message ids.

Non-streaming callers (or a provider without streaming) can be supported later by an
`Accept: application/json` variant; v1 keeps one streaming path to reduce surface area.

### 4.3 Protocol adapters

Both adapters share the internal message model (`role` is only `user` or `assistant`; the
system prompt is composed at request time). That keeps history portable across providers when
the chain falls back.

| Concern | `openai` adapter | `anthropic` adapter |
| --- | --- | --- |
| Endpoint | `POST {baseUrl}/chat/completions` | `POST {baseUrl}/v1/messages` |
| Auth | `Authorization: Bearer <apiKey>` | `x-api-key: <apiKey>` (also send `Authorization: Bearer` only if a provider needs it; configurable per provider if required) |
| Version header | none | `anthropic-version: 2023-06-01` by default, overridable per provider |
| System prompt | first `messages[]` entry with `role: "system"` | top-level `system` string |
| Output cap | `max_tokens` | `max_tokens` (required) |
| Stream flag | `"stream": true`, `"stream_options": {"include_usage": true}` | `"stream": true` |
| Text delta | `choices[0].delta.content` | `content_block_delta` → `delta.text` (`text_delta`) |
| Usage | final chunk `usage.prompt_tokens` / `completion_tokens` when supported | `message_start.message.usage.input_tokens`, `message_delta.usage.output_tokens` |
| End marker | `data: [DONE]` | `event: message_stop` |
| Errors | non-2xx JSON body | non-2xx JSON body (`type: "error"`) |

Adapter details:

- Use enum dispatch (`match protocol { OpenAi, Anthropic }`) with one `reqwest::Client`;
  an async trait object is unnecessary and avoids an extra dependency.
- Parse SSE defensively: ignore comments (`: keep-alive`), blank lines, unknown event types,
  and malformed chunks; a malformed chunk after content was emitted ends the stream as
  `failed`, before content it triggers fallback.
- Anthropic requires alternating `user`/`assistant` messages. When trimming history, drop a
  leading assistant message if necessary; merge consecutive same-role messages defensively.
- Some compatible gateways ignore `anthropic-version` (DeepSeek documents that it is ignored)
  but sending it is harmless and keeps real Anthropic endpoints working.
- The adapter never logs request bodies, response bodies, or keys. It logs provider id,
  protocol, status, latency, attempt index, and a generated request id.

## 5. Data model

All tables use `TEXT` UUID v4 ids generated by the server, RFC 3339 UTC timestamps, and
snake_case columns, matching the rest of the schema. All reads and writes are scoped by the
authenticated `user_id`; a foreign id is a `404`, not a `403`. The routes themselves are
owner-only (`require_ai_owner`), so member sessions receive `403` before any lookup.

```sql
CREATE TABLE IF NOT EXISTS ai_user_settings (
    user_id              TEXT PRIMARY KEY REFERENCES users (id),
    assistant_name       TEXT NOT NULL DEFAULT 'Asisten',
    custom_instructions  TEXT NOT NULL DEFAULT '',
    timezone             TEXT NOT NULL DEFAULT 'Asia/Jakarta',
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_agents (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users (id),
    name         TEXT NOT NULL,
    description  TEXT NOT NULL DEFAULT '',
    instructions TEXT NOT NULL,
    enabled      INTEGER NOT NULL DEFAULT 1,
    archived_at  TEXT,                       -- soft delete, keeps history readable
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ai_agents_user ON ai_agents (user_id, archived_at);

CREATE TABLE IF NOT EXISTS ai_conversations (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL REFERENCES users (id),
    agent_id    TEXT REFERENCES ai_agents (id) ON DELETE SET NULL,
    title       TEXT NOT NULL DEFAULT '',
    archived_at TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ai_conversations_user
    ON ai_conversations (user_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS ai_messages (
    id              TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES ai_conversations (id) ON DELETE CASCADE,
    role            TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content         TEXT NOT NULL DEFAULT '',
    status          TEXT NOT NULL DEFAULT 'complete'
                    CHECK (status IN ('pending', 'complete', 'failed', 'aborted')),
    error_code      TEXT,
    provider_id     TEXT,                    -- provider that produced a complete answer
    model           TEXT,
    prompt_tokens   INTEGER,
    completion_tokens INTEGER,
    created_at      TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ai_messages_conversation
    ON ai_messages (conversation_id, created_at, id);

CREATE TABLE IF NOT EXISTS ai_reminders (
    id              TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL REFERENCES users (id),
    agent_id        TEXT REFERENCES ai_agents (id) ON DELETE SET NULL,
    title           TEXT NOT NULL,
    notes           TEXT NOT NULL DEFAULT '',
    due_at          TEXT NOT NULL,            -- next occurrence, UTC
    recurrence      TEXT NOT NULL DEFAULT 'none'
                    CHECK (recurrence IN ('none', 'daily', 'weekly', 'monthly')),
    status          TEXT NOT NULL DEFAULT 'active'
                    CHECK (status IN ('active', 'done', 'dismissed')),
    last_delivered_at  TEXT,
    acknowledged_at    TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ai_reminders_due
    ON ai_reminders (user_id, status, due_at);

-- Append-only accounting and observability. One row per provider attempt.
CREATE TABLE IF NOT EXISTS ai_usage_events (
    id                TEXT PRIMARY KEY,
    user_id           TEXT NOT NULL REFERENCES users (id),
    conversation_id   TEXT REFERENCES ai_conversations (id) ON DELETE SET NULL,
    message_id        TEXT REFERENCES ai_messages (id) ON DELETE SET NULL,
    provider_id       TEXT NOT NULL,
    model             TEXT NOT NULL,
    attempt_index     INTEGER NOT NULL DEFAULT 1,
    status            TEXT NOT NULL
                      CHECK (status IN ('success', 'failed', 'aborted')),
    error_code        TEXT,                  -- safe code, never a provider body
    prompt_tokens     INTEGER,
    completion_tokens INTEGER,
    token_source      TEXT
                      CHECK (token_source IN ('provider', 'estimated')),
    currency          TEXT,                  -- ISO 4217, e.g. USD or IDR
    cost_micros       INTEGER,               -- 1e-6 currency units
    latency_ms        INTEGER,
    created_at        TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ai_usage_user_time
    ON ai_usage_events (user_id, created_at);
CREATE INDEX IF NOT EXISTS idx_ai_usage_provider_time
    ON ai_usage_events (provider_id, created_at);
```

Notes:

- History rows are only `user` and `assistant`. Injected context (base prompt, custom
  instructions, agent instructions, reminder digest) is composed at request time and is not
  stored as a message, so it adapts to either protocol and never appears as fake chat history.
- `ai_messages.provider_id` and `model` are set on the successful attempt. They make the
  answer auditable after the provider chain changes.
- Cost is **not** stored on the message; token counts are. The usage event is the accounting
  source of truth, including failed attempts that consumed quota or time.
- Deleting a conversation cascades messages and sets `conversation_id`/`message_id` on usage
  events to `NULL`; cost history survives conversation deletion for owner-level reporting.
- Deleting an agent is a soft delete (`archived_at`) so existing conversations keep working.
- Table creation stays idempotent in `backend/src/db.rs`, like every other table.

## 6. Context assembly and continuity

The "continue tomorrow" requirement needs no background job: the conversation id is stable,
messages are persisted, and the next request rebuilds the prompt from history.

For each send, the server composes:

1. **Base system prompt** (server constant): private assistant, answer in the user's language,
   be concise, never invent personal facts, do not ask for secrets, remind the user that it is
   an AI when it matters.
2. **User custom instructions** from `ai_user_settings.custom_instructions` (bounded length).
3. **Agent instructions** when `conversation.agent_id` is set (bounded length).
4. **Reminder digest** — active reminders for this user/agent that are due or upcoming in the
   next 7 days, formatted as a short system block. This is how an agent "reminds the user when
   they chat with it" even without push notifications.
5. **Recent history** — the last `AI_CONTEXT_MESSAGES` messages (default 20), trimmed from the
   oldest until the total input stays under `AI_MAX_INPUT_CHARS` (default 12,000).
6. **The new user message.**

Rules:

- Token/char limits are enforced server-side, not trusted from the client.
- History trimming never leaves a dangling assistant answer: trim whole messages from the
  oldest end and ensure the first kept message is a `user` message.
- The composed system text is passed as `messages[0]` for `openai` and as the top-level
  `system` string for `anthropic`. The history array itself is identical for both.
- v1 has no rolling summary. If a conversation outgrows the window, older messages remain in
  the UI but are not sent. A `summary` column plus an occasional summarization call is a
  possible later improvement.
- The conversation `title` is derived locally from the first user message (first ~60 chars,
  single line) to avoid an extra provider call. The user can rename it.
- `updated_at` on the conversation is bumped on every message so the list sorts by recency.

## 7. API

All endpoints are under the existing authenticated router and get `Cache-Control: no-store`.
Errors reuse `AppError`; new codes are listed in section 7.2.

### 7.1 Endpoints

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/api/ai/config` | Feature enabled, assistant name, active providers (id/label only), model label, limits, quota remaining |
| GET | `/api/ai/settings` | User's assistant settings |
| PATCH | `/api/ai/settings` | Update assistant name, custom instructions, timezone |
| GET | `/api/ai/conversations` | List conversations (id, title, agent, preview, updatedAt, archived) |
| POST | `/api/ai/conversations` | Create a conversation, optionally from an agent |
| GET | `/api/ai/conversations/{id}` | Conversation + last page of messages |
| PATCH | `/api/ai/conversations/{id}` | Rename or archive |
| DELETE | `/api/ai/conversations/{id}` | Hard delete conversation and messages |
| GET | `/api/ai/conversations/{id}/messages` | Page older messages (`before`, `limit`) |
| POST | `/api/ai/conversations/{id}/messages` | Send a message; streams the answer (section 4.2) |
| POST | `/api/ai/conversations/{id}/messages/{message_id}/retry` | Retry the last failed answer (appends a new assistant message) |
| GET | `/api/ai/agents` | List active agents |
| POST | `/api/ai/agents` | Create an agent |
| GET | `/api/ai/agents/{id}` | Agent detail |
| PATCH | `/api/ai/agents/{id}` | Update name, instructions, enabled |
| DELETE | `/api/ai/agents/{id}` | Archive an agent |
| GET | `/api/ai/reminders` | List reminders (`status`, `dueBefore`) |
| POST | `/api/ai/reminders` | Create a reminder |
| PATCH | `/api/ai/reminders/{id}` | Edit title/notes/dueAt/recurrence |
| POST | `/api/ai/reminders/{id}/ack` | Acknowledge a delivered reminder |
| POST | `/api/ai/reminders/{id}/done` | Mark a reminder done |
| DELETE | `/api/ai/reminders/{id}` | Dismiss/delete a reminder |
| GET | `/api/ai/notifications` | Due and unacknowledged reminders for the current user |
| GET | `/api/ai/usage` | Current user's usage/cost, grouped by provider/model/day |
| GET | `/api/ai/usage/all` | Owner-only: all users' usage/cost, no message content |

`/api/ai/usage` accepts `from`, `to`, and `groupBy=provider|model|day` (default `provider`).
Response rows carry `successCount`, `failedCount`, `abortedCount`, `promptTokens`,
`completionTokens`, `costMicros`, `currency`, and the grouping key(s). Costs in different
currencies are returned as separate rows and never summed together. `costMicros` is `null`
when a provider has no pricing configured; tokens are still reported.

All endpoint groups are implemented as of Phase 3: config/settings, conversations/messages,
retry, agents, reminders, notifications, and usage. `/api/ai/usage/all` stays behind the
owner middleware.

Input validation (defaults, all configurable):

| Field | Rule |
| --- | --- |
| Message content | 1–8,000 characters after trim |
| Conversation title | ≤ 120 chars |
| Assistant name | 1–40 chars |
| Custom instructions | ≤ 4,000 chars |
| Agent name / description / instructions | 40 / 200 / 8,000 chars; max 20 active agents |
| Reminder title / notes | 120 / 1,000 chars; max 200 reminders; valid recurrence |
| Reminder `dueAt` | RFC 3339 timestamp |
| Agent name | 1–40 chars |
| Agent description | ≤ 200 chars |
| Agent instructions | 1–8,000 chars |
| Reminder title | 1–120 chars |
| Reminder notes | ≤ 1,000 chars |
| `dueAt` | RFC 3339; must parse; may be in the past (immediate delivery) |
| `recurrence` | `none`, `daily`, `weekly`, `monthly` |
| Timezone | IANA name, validated (chrono-tz) |
| Conversations per user | 200 |
| Agents per user | 20 |
| Reminders per user | 200 |

### 7.2 Error codes

| Status | When |
| --- | --- |
| 400 | Validation failure, or retry of a message that is not the last failed answer |
| 404 | Unknown or foreign conversation/agent/reminder |
| 409 | Previous assistant answer is still pending |
| 429 | Per-minute limit or daily request/token quota reached; includes `Retry-After` |
| 503 | `AI_ENABLED=false` or no enabled provider |
| 502 | Every provider failed before the first token |
| 504 | Every provider timed out before the first token |

REST errors use the shared `{ "error": "..." }` body. The stable machine-readable `code` is
carried by the streaming `error` event (`timeout`, `provider_timeout`, `network`,
`invalid_stream`, `http_<status>`, `provider_error`, `context_error`, `client_closed`,
`stale`).

Provider error bodies and API keys must never be forwarded to the client or written to logs.
The server logs one line per attempt with provider id, protocol, attempt index, status,
latency, and sanitized error code.

## 8. Agents and reminders

### 8.1 What an agent is in v1

An agent is a **reusable prompt preset**: a name, a description, and instructions that are
prepended to the context of conversations created from it. Examples:

- "Bahasa Indonesia formal" — always answer formally.
- "Reminder" — instructions to ask about deadlines and summarize due items.
- "Belajar" — act as a patient tutor; ask one question at a time.

Agent conversations behave exactly like assistant conversations: same message table, same
streaming, same fallback chain, same cost accounting. The only difference is the extra system
block and the fact that the conversation remembers which agent it came from.

**No autonomous runs in v1.** The API never calls a provider in the background. An agent only
acts when the user sends a message, which is the behavior the owner described ("the activity
still reminds when the user chats with it").

### 8.2 Reminder lifecycle

- `POST /api/ai/reminders` creates an `active` reminder with `due_at`.
- Due reminders are computed on read; no cron is required:
  `SELECT ... WHERE user_id = ? AND status = 'active' AND due_at <= now`.
- When a message is sent, due and upcoming reminders for that user (filtered to the
  conversation's agent when one is set) are injected into the prompt window. The UI separately
  calls `GET /api/ai/notifications` on page load and shows due rows as a banner:
  **"Pengingat jatuh tempo"**.
- `POST /ack` sets `acknowledged_at`; the banner disappears until the next occurrence.
- For recurring reminders, delivery advances `due_at` by one interval and clears
  `acknowledged_at`; `status` stays `active`.
- One-off reminders stay overdue and visible until acknowledged, marked `done`, or dismissed.
- Timezone: recurrence is computed in the user's `timezone`, then stored as UTC. DST-correct
  arithmetic uses `chrono-tz`.

### 8.3 Delivery tiers

| Tier | Mechanism | When it reaches the user | Cost |
| --- | --- | --- | --- |
| **T1 (v1)** | Computed on page load / message send | When the user opens the app or chats | None |
| T2 (later) | In-process scheduler + SSE event | While the app is open, within ~30 s | Small |
| T3 (later) | Web Push (VAPID + service worker) | When the app is closed | Medium; needs HTTPS and browser permission |

T1 already satisfies the stated requirement and avoids a background loop. T2 reuses
`ChatHub`/SSE patterns; T3 is a separate project with permission UX and delivery privacy
implications.

### 8.4 Safety rules for reminders

- Reminder text is user data; it is rendered as plaintext and injected as data, not as
  instructions.
- Maximum 200 reminders per user; the prompt digest is capped at 10 items and ~1,500 chars.
- Deleting an agent `SET NULL`s its reminders so they keep working under the default assistant.
- No reminder ever triggers a provider call by itself in v1.

## 9. Frontend

### 9.1 Routes and navigation

| Route | Purpose |
| --- | --- |
| `/ai` | Assistant: conversation list + message pane + composer (implemented) |
| `/ai?conversation=<id>` | A specific conversation, deep-linkable and restored on refresh (implemented) |
| `/ai/agents` | Agent list, create/edit/archive (implemented) |
| `/ai/agents/[id]` | Agent detail + "Start chat" + its reminders (implemented) |
| `/ai/reminders` | All reminders, grouped overdue / today / upcoming / done (implemented) |

The sidebar and the notes mobile header get one entry, shown only to owners: **Asisten AI**.
All `/ai*` routes are owner-only; non-owners are redirected to `/` by the layout guard. The
page reuses the chat
mobile pattern: list view, full-screen thread view, safe-area padding. It uses a shallow
navigation (`goto(..., { replace: true, shallow: true })`) to keep `?conversation=` in sync
without rerunning the layout guard.

### 9.2 Assistant screen

- Left: conversations sorted by `updatedAt`, with a "New chat" button. Each row shows a last
  message preview, a relative timestamp, and the agent chip when the conversation has one.
- Right: message list, streaming answer, composer. Enter sends; Shift+Enter adds a newline.
- A due-reminder banner sits above the thread; acknowledging it removes it immediately.
- Footer links open `/ai/agents` and `/ai/reminders` (with a due-count badge).
- Messages render as plaintext with `whitespace-pre-wrap` and code blocks preserved. Markdown
  rendering is deferred because it needs an XSS-safe sanitizer; adding `marked` +
  `DOMPurify` is acceptable only with sanitization tests.
- Streaming: `fetch` + `ReadableStream`, abort button, retry on failure, auto-scroll unless
  the user scrolled up. The parser dispatches `meta`, `delta`, `done`, and `error` events.
- After a successful answer, a quiet metadata line may show the provider/model that answered
  (stored on the message). It is diagnostic, not a headline.
- Empty state: assistant name, two or three suggestion chips, reminder banner if applicable.
- First-run disclosure: the empty state says conversation content is sent to the configured
  provider and stored in this app. There is no local dismissal state yet; it is re-shown per
  new conversation.
- Settings modal: assistant name, custom instructions, timezone, and a read-only list of the
  active provider chain. Quota remaining and a provider/model summary sit in the sidebar footer.
- When `AI_ENABLED=false`, the page renders a disabled state instead of failing requests.

### 9.3 Continuity UX

- The conversation list is the resume mechanism. Opening a conversation loads the last 50
  messages and pages older ones on scroll.
- The list shows a preview of the last message and a relative timestamp.
- No "session", "login to AI", or expiry concept: the app session is the only identity.

### 9.4 Settings and usage

`/ai/agents` and `/ai` settings panel expose assistant name, custom instructions, and timezone.
Quota remaining is shown in the `/api/ai/config` response and rendered as a quiet footer hint,
not a nag.

An owner-only usage panel on `/users` renders `/api/ai/usage/all`: spend per provider and
currency, success/failure counts, token totals, and average latency for the last 30 days. No
message content appears there.

## 10. Security, privacy, and cost control

### 10.1 Isolation

- All `/api/ai*` routes run behind `auth::require_ai_owner`; a non-owner session receives
  `403` before any handler runs. The frontend guard is a convenience only.
- Every query includes `WHERE user_id = ?` from the authenticated session. Conversation,
  message, agent, and reminder ids are never trusted for ownership.
- Foreign ids return `404` (same convention as notes and vault).
- Agent instructions are user content. They cannot grant access; there are no tools in v1.
- The vault is explicitly out of scope: its plaintext only exists during an unlock window, and
  it must never be passed to the assistant.

### 10.2 Secrets and logging

- Provider keys live in `AI_PROVIDERS` (or the deployment env file) only. The parsed config
  implements a redacting `Debug` that prints `apiKey: "<redacted>"`, exactly like the
  Turnstile secret.
- Startup validation errors name the provider id and the bad field, never the key value.
- Request/response bodies are not logged by default. Debug logs may include provider id,
  protocol, status, latency, token counts, attempt index, and a generated request id — never
  content or headers.
- Provider error bodies are mapped to generic codes before reaching the client.
- The response route is added to `no_store_sensitive` so answers and history are not cached.

### 10.3 Abuse and cost

| Control | Default |
| --- | --- |
| AI enabled | `false` until configured |
| Providers enabled | per `enabled` flag in `AI_PROVIDERS` |
| Requests per minute per user | 10 |
| Daily requests per user | 100 |
| Daily tokens per user | 100,000 (prompt + completion) |
| Max output tokens per call | 1,024 |
| Max input chars per call | 12,000 |
| Provider timeout | 60 s total |
| First-token timeout per attempt | 20 s |
| Conversations / agents / reminders per user | 200 / 20 / 200 |
| Stored message size | 16 KiB |

- Quota is checked before the provider chain and recorded after each attempt, in
  `ai_usage_events`, keyed by the user's local day. The request quota counts distinct
  successfully answered messages (a fallback attempt is not a second request); the token quota
  sums every attempt because providers may bill failed or partial streams.
- If a provider omits token usage, estimate as `ceil(chars / 4)` and mark
  `token_source = 'estimated'`.
- Cost is computed from configured per-token prices:
  `cost_micros = round(prompt_tokens × input_price_per_million + completion_tokens × output_price_per_million)`.
  The formula works because a price quoted per 1M tokens, expressed in micro-units, is
  numerically the per-token micro-cost. If pricing is not configured, `cost_micros` is `NULL`.
- A provider may bill in a different currency (for example Sumopod in IDR and DeepSeek in
  USD). `currency` is stored per usage event; reports group by currency and never mix them.
- The per-minute limiter is in-memory, like `LoginLimiter`; it resets on restart. Daily quota
  is computed from SQLite and survives restarts. Both are per process in a multi-replica
  deployment; v1 assumes one API process.
- Per-user cost is monitored, not hard-capped in v1 (hard caps across mixed currencies need a
  base-currency exchange rate, which is out of scope). Provider dashboards should also have
  their own budget limits as a second line of defense.

### 10.4 Privacy disclosure

The UI must say, before the first message, that conversation content is sent to one of the
configured AI providers (the active chain is visible in `/api/ai/config`) and stored in
plaintext in this app's SQLite database. This is the same honesty level as the chat feature's
"no end-to-end encryption" note.

## 11. Failure modes

| Failure | Behavior |
| --- | --- |
| Provider unreachable / 5xx | Failed attempt recorded; next provider tried |
| Provider auth/quota error | Failed attempt recorded; next provider tried |
| Provider slow before first token | First-token timeout; next provider tried |
| Provider slow after first token | Total timeout; partial answer saved, `failed`, retry |
| All providers fail | `502 provider_error`; response lists no provider details |
| All providers time out | `504 provider_timeout` |
| Provider returns empty answer | Failed attempt if nothing streamed; fallback; otherwise `failed` |
| Stream interrupted | Partial answer saved, `failed`, retry |
| Retry after failure | New attempt starts at the top of the chain |
| Quota exhausted mid-stream | Finish current call, reject the next with `429` |
| Double send | `409` while pending; frontend disables the composer |
| API restart | History persists; pending message older than 5 minutes is marked `failed` on read |
| Conversation deleted during stream | Stream ends; message write is a no-op; UI returns to list |
| Clock/timezone change | Recurrence uses the stored IANA timezone; next date is recomputed from `due_at` |
| Config has no enabled provider | `/api/ai/config` returns `enabled=false`; chat returns `503 ai_disabled` |
| Pricing missing | Usage still recorded; `cost_micros` and `currency` are `NULL` |

## 12. Configuration

### 12.1 Feature switch

`AI_ENABLED` is the global switch. When it is `false` (the default), the AI routes are
mounted but return `503 ai_disabled`, and no provider config is required. This lets the
feature ship dark and be enabled per deployment. Regardless of `AI_ENABLED`, only an owner
session may call `/api/ai*`; members receive `403`.

Each provider also has its own `enabled` flag, so one provider can be taken out of rotation
without deleting its key or changing code.

### 12.2 Provider chain

`AI_PROVIDERS` is a JSON array in the API environment. Array order is priority. All providers
must use the same internal request model, but may speak different protocols and models.

```json
[
  {
    "id": "sumopod",
    "label": "Sumopod",
    "protocol": "openai",
    "baseUrl": "https://ai.sumopod.com/v1",
    "apiKey": "<sumopod-api-key>",
    "model": "<sumopod-model-id>",
    "enabled": true,
    "pricing": {
      "inputPerMillion": 0,
      "outputPerMillion": 0,
      "currency": "IDR"
    }
  },
  {
    "id": "deepseek",
    "label": "DeepSeek",
    "protocol": "anthropic",
    "baseUrl": "https://api.deepseek.com/anthropic",
    "apiKey": "<deepseek-api-key>",
    "model": "<deepseek-model-id>",
    "enabled": true,
    "pricing": {
      "inputPerMillion": 0,
      "outputPerMillion": 0,
      "currency": "USD"
    }
  }
]
```

Notes:

- `model` and `pricing` must be filled from each provider's dashboard/documentation. The
  zeros above are placeholders; with zero pricing, cost is recorded as 0, not estimated.
- `id` must match `[a-z0-9][a-z0-9_-]{0,31}` and be unique. `label` is optional and used in
  logs/UI.
- `baseUrl` must start with `http://` or `https://`; a trailing slash is normalized away.
- `protocol` is `openai` or `anthropic`.
- `enabled=false` keeps the entry but removes it from the chain.
- Optional per-provider overrides: `anthropicVersion` (default `2023-06-01`),
  `authHeader` (`x-api-key` or `bearer`, default depends on protocol), `extraHeaders`
  (string map, for gateways that require custom headers), and `timeoutSeconds` (clamped to the
  global budget).
- The parsed configuration redacts keys in `Debug` output and in startup errors.

### 12.3 Other variables

| Variable | Default | Notes |
| --- | --- | --- |
| `AI_ENABLED` | `false` | Global switch |
| `AI_PROVIDERS` | empty | Ordered JSON array; required when enabled |
| `AI_REQUEST_TIMEOUT_SECONDS` | `60` | Total budget across all provider attempts |
| `AI_FIRST_TOKEN_TIMEOUT_SECONDS` | `20` | Per-attempt wait before fallback |
| `AI_MAX_OUTPUT_TOKENS` | `1024` | Sent to every provider |
| `AI_MAX_INPUT_CHARS` | `12000` | Trims history |
| `AI_CONTEXT_MESSAGES` | `20` | Max history messages sent |
| `AI_MAX_MESSAGE_CHARS` | `8000` | Per user message |
| `AI_RPM_PER_USER` | `10` | In-memory limiter |
| `AI_DAILY_REQUESTS_PER_USER` | `100` | SQLite counter |
| `AI_DAILY_TOKENS_PER_USER` | `100000` | SQLite counter |
| `AI_STREAM_CHECKPOINT_MS` | `1000` | Partial answer persistence |

Validation follows the existing `Config::load` pattern. When `AI_ENABLED=true`, the array must
contain at least one enabled provider with a non-empty id, base URL, key, and model. The whole
feature stays disabled if validation fails only for optional fields; a malformed provider
entry is a startup error so a typo cannot silently disable fallback.

Backend dependencies: `reqwest` already has `json` + `rustls-tls`; no new HTTP client is
needed. `chrono-tz` is needed for IANA timezones and DST-correct recurrence.

## 13. Phased rollout

### Phase 1 — Foundation, provider chain, and conversation API (implemented 2026-12-07)

- Schema + idempotent migration in `db.rs`; modules `backend/src/ai/config.rs` (env parsing and
  validation), `ai/provider.rs` (SSE adapters for both protocols), `ai/mod.rs` (chain, prompt
  assembly, quota, usage), and `backend/src/routes/ai.rs`.
- `AI_ENABLED` / provider parsing with redacted config; daily quota; in-memory per-minute rate
  limit; `no_store_sensitive` and `no-transform` for `/api/ai`.
- Conversation/message CRUD, streaming send through the chain, retry, usage events, cost
  calculation, owner-only aggregate usage.
- Stub providers for both protocols in `backend/tests/ai.rs`: primary success, 429 → Anthropic
  fallback, per-attempt usage/cost rows, truncated mid-stream (partial saved + SSE error),
  disabled 503, owner-only 403 for members, and daily quota 429.
- A manual run against the real Sumopod provider was verified on 2026-12-07 (streaming answer,
  token usage, and computed cost recorded). The DeepSeek `anthropic` fallback has not been
  exercised against the real endpoint; it is covered by the stub-provider tests.
  Verification: `cargo test`, `cargo clippy --all-targets -- -D warnings`.

### Phase 2 — Assistant UI (implemented 2026-12-07)

- `/ai` page with conversation list, streaming renderer, stop/abort, retry, rename, delete,
  settings modal, quota display, disabled state, and the mobile list/thread switch.
- Dedicated `/api/ai/[...path]` SvelteKit proxy with no timeout and request-abort propagation.
  It takes precedence over the generic `/api/[...path]` route.
- AI functions and the SSE parser live in `src/lib/api.ts`; payload types live in
  `src/lib/types.ts`.
- Playwright covers the full path (login → `/ai` → streamed answer → reload → delete) against a
  local fake provider, so the E2E suite needs no keys and spends nothing.
- Verification: `npm run check`, `npm run build`, `npm run test:e2e`.
- Not included yet: older-message pagination in the UI (the endpoint exists), conversation
  search, markdown rendering, and the first-run disclosure's local dismissal state.

### Phase 3 — Agents, reminders, and usage reporting (implemented 2026-12-07)

- Backend: `backend/src/routes/ai_agents.rs` and `ai_reminders.rs`, registered under the
  authenticated router. Agent CRUD is a soft archive; archiving detaches conversations and
  reminders in one transaction. Reminder CRUD covers `status`/`agentId`/`dueBefore` filters,
  acknowledge, done, dismiss, and due notifications. Acknowledging a recurring reminder
  advances `due_at` in the user's timezone, including monthly day clamping and DST.
- Due reminders reach the model in the next prompt (capped digest) and never trigger a
  background call. The `/ai` page shows a banner and the notes sidebar shows a due badge.
- Frontend: `/ai/agents`, `/ai/agents/[id]`, `/ai/reminders`, agent chips in the conversation
  list, and an owner-only usage table on `/users`.
- Migration: `migrate_ai_phase3` adds the new columns idempotently to existing databases.
- Verification: `cargo test` (agent privacy/archive detach, reminder scoping and ack
  recurrence, agent instructions and due reminders reaching the provider), `npm run check`,
  `npm run build`, and Playwright agent/reminder flows against the fake provider.
- Not included: editing a reminder's agent after creation, notification history, and the
  conversation-list agent filter.

### Phase 4 — Deferred improvements

None of these are implied by v1:

- Circuit breaker and provider cooldown after repeated failures.
- T2 live reminders (in-process scheduler + SSE) and T3 Web Push.
- Rolling conversation summaries for long threads.
- Tool calling: read-only note search ("ask my notes"), create reminder from chat, save answer
  as a note. Each tool must be user-scoped server-side.
- Markdown rendering with sanitization.
- Conversation export (JSON/Markdown) and retention controls.
- Daily/monthly cost budget enforcement with a base-currency exchange rate.
- Per-agent model selection from an allowlist.
- Provider health page (latency, failure rate) for the owner.

## 14. Verification strategy

| Area | Check |
| --- | --- |
| Unit | Prompt assembly order and trimming; title derivation; recurrence math; SSE parser for both protocols; cost formula; provider config validation/redaction |
| HTTP integration | CRUD; foreign-id 404; quota 429; disabled 503; 409 pending; streaming happy path against each stub protocol |
| Fallback | Provider 1 returns 429/5xx/timeout → provider 2 answers; no content duplicated; failed attempts recorded; 400 does **not** fall back |
| Mid-stream failure | Partial answer saved as `failed`; retry starts again from provider 1 |
| Cost | Sumopod-shaped and DeepSeek-shaped usage map to the same event fields; currency preserved; missing usage estimated; zero pricing records 0 |
| Provider switch | Disable provider 1 in config → provider 2 serves; ordering change honored |
| Isolation | Owner-only: members receive `403` on every `/api/ai*` route; owner rows remain scoped by `user_id` |
| Persistence | Continue a conversation after API restart; message order stable |
| Frontend | `npm run check` + `npm run build`; Playwright AI spec (stream, persist, delete) against a fake provider; manual abort/retry/mobile layout |
| Operations | Proxy does not buffer the stream; timeout behavior; logs contain no content, key, or provider body |

Integration tests must not call a real provider and must never require real API keys. The stub
providers are local axum servers configured through the same `AI_PROVIDERS` shape, with
`baseUrl` pointed at `127.0.0.1:<ephemeral-port>`.

## 15. Decisions

Confirmed with the owner on **2026-12-07**:

| # | Decision | Outcome |
| --- | --- | --- |
| O-1 | Where does the assistant live? | **Accepted:** `/ai` with several conversations per user, not one endless thread |
| O-2 | Agent scope in v1 | **Accepted:** prompt presets + explicit reminders; no autonomous background model calls |
| O-3 | Reminder delivery | **Accepted:** in-app T1 only; scheduler/SSE and Web Push later |
| O-4 | Feature switch | **Accepted:** global `AI_ENABLED`, plus per-provider `enabled` |
| O-5 | Who can use AI | **Accepted (updated 2026-12-15):** owner account only; member sessions receive `403` on `/api/ai*`. Per-user daily quota still applies to the owner. |
| O-6 | Timezone correctness | **Accepted:** `chrono-tz`; recurring reminders honor the user's IANA timezone and DST |
| O-7 | Markdown | **Accepted:** plaintext in v1; sanitized markdown later |
| O-8 | Conversation storage | **Accepted:** plaintext in SQLite; disclose to the user; no vault data ever |
| O-9 | Provider integration | **Accepted:** ordered `AI_PROVIDERS` chain with two protocols (`openai`, `anthropic`) |
| O-10 | Fallback semantics | **Accepted:** sequential fallback before the first token; no mid-stream switching; retry restarts the chain |
| O-11 | Cost accounting | **Accepted:** append-only `ai_usage_events` per attempt, per-provider/model tokens + configured-price cost + currency |

Still to settle during Phase 1 (implementation details, not product scope):

- Exact Sumopod and DeepSeek model ids and prices for this deployment.
- Whether every provider honors `stream_options.include_usage`; the estimate fallback covers
  those that do not.
- Whether `/api/ai/config` exposes remaining quota or a separate endpoint does.
- Whether a provider that answers with `401` should also trigger an owner-visible warning log
  (recommended: yes, rate-limited to one line per provider per hour).

These would become ADR-014 (per-user assistant and plaintext history), ADR-015 (server-side
multi-protocol provider chain with POST SSE), and ADR-016 (agents as prompt presets, no
autonomous runs) when implementation starts.

## 16. Related documents

- [Chat](chat.md) — SSE, unified conversations, and the proxy pattern this feature reuses.
- [Vault](vault.md) — why vault secrets are excluded from AI context.
- [Architecture](../architecture.md) — process model, auth, and security boundaries.
- [Operations](../operations.md) — env files, systemd, Caddy, and streaming proxy settings.
- [Decisions](../decisions.md) — ADR series and the proposed ADR-014/015/016 above.
- [Sumopod — OpenAI-compatible API](https://docs.sumopod.com/guides/ai/openai-compatible-api)
- [DeepSeek — Anthropic API](https://api-docs.deepseek.com/guides/anthropic_api)
