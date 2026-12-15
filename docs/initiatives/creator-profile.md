# Creator profile initiative — public creator site

| | |
| --- | --- |
| Status | **In progress** — static Astro build exists locally at `../creator-profile`; not yet in a Git remote or deployed |
| Audience | Owner, designer, contributor |
| Last updated | 2026-12-09 |
| Related | [Docs index](../README.md) · [Project plan](../plan.md) · [Architecture](../architecture.md) · [Operations](../operations.md) |
| Implementation home | New repository `creator-profile` (to be created); not this repository |

This document plans a **public profile site for a content creator** — Gema Pertiwi
(`@gm.pertiwi`), a family travel and lifestyle reviewer based in Jakarta — separate from the
private my-notes application. It covers the product intent, information architecture,
technical approach, privacy constraints, and delivery phases.

## 1. Summary

Build a fast, static, one-page (later multi-section) creator profile at
`gm-pertiwi.simpul.fyi` that helps Gema Pertiwi present her brand, showcase content, and
receive collaboration inquiries from hotels, restaurants, playgrounds, and kids-activity
operators.

The site is deliberately **separate from my-notes**. It has no login, no backend, no
database, and no access to any private data. It is a static build deployed to Cloudflare
Pages.

## 2. Context and problem

The creator currently has no owned home on the web. Brand collaboration requests arrive
through social DMs, where there is no durable place to show a bio, content pillars, past
partners, audience data, or a media kit.

**Public profile snapshot (2026-12-09, from the public Instagram profile):**

| Field | Value |
| --- | --- |
| Display name | Gema Pertiwi |
| Handle | `@gm.pertiwi` (Instagram, Threads) |
| Positioning | Reviews of family trips, hotels, food, playgrounds; collab via DM |
| Location | Jakarta |
| Followers (Instagram) | 38.8K (public snapshot; date it wherever it is shown) |
| Link-in-bio | Aggregator page (replace with the owned domain once live) |
| Highlights (sampled) | Hotel/restaurant visits, family destinations, kids' activities |
| TikTok | `@gema.pertiwi` — https://www.tiktok.com/@gema.pertiwi (follower count to be read from the app; TikTok blocks anonymous scraping) |

The niche is therefore **family travel and lifestyle**: hotel stays and staycations,
family-friendly dining, playgrounds, and kids' activities — mostly Jakarta and surrounding
areas. The profile must speak to two audiences: parents looking for a recommendation, and
brands looking for a credible reviewer.

Adding a public profile as a route inside my-notes was considered and rejected:

- The my-notes frontend is client-rendered (`ssr = false`) and every route except `/login`
  is behind the auth guard in `frontend/src/routes/+layout.server.ts`. A public page there
  would have poor SEO, broken link previews, and would weaken the security boundary of a
  private app.
- The profile needs different concerns: static generation, social preview images, sitemap,
  and CDN caching. my-notes needs the opposite: private, dynamic, authenticated.
- Deployment coupling: updating a bio should never require touching the API, VPS, Caddy, or
  systemd units.

## 3. Goals

1. Give the creator a credible, owned home that can be linked from every social bio.
2. Make collaboration easy: clear positioning, proof (brands/testimonials), and one contact
   path.
3. Ship fast and cheap: static site, free hosting, no server maintenance.
4. Keep content easy to update without risking the my-notes deployment.
5. Be excellent on mobile, because most traffic arrives from Instagram/TikTok in-app
   browsers.
6. Stay useful to parents: every piece of content should help a family decide whether a
   place is worth the trip.

## 4. Non-goals

- Not a blog, newsletter, store, or membership site.
- Not a content management system in phase 1.
- Not a replacement for Instagram/TikTok; it is the canonical hub those platforms link to.
- No user accounts, comments, or private data.
- No analytics that require a cookie banner.
- Not part of the my-notes API or database.

## 5. Assumptions and open questions

**Assumptions**

- The profile is public and indexable by search engines.
- Primary language is Indonesian; an English toggle is optional and deferred.
- The creator's audience is primarily mobile.
- Collaboration contact happens by email or a form, not by phone number.
- The creator's family may appear in her content; the site treats children's images as a
  separate, explicit consent decision rather than a default.

**Open questions (resolve before phase 1)**

| # | Question | Why it matters | State |
| --- | --- | --- | --- |
| Q1 | Final public name and handle | Brand, domain, page title, social consistency | Resolved: Gema Pertiwi, `@gm.pertiwi` |
| Q2 | `hello.simpul.fyi` or her own domain | Own domain is stronger long term; subdomain ships faster | Resolved: `gm-pertiwi.simpul.fyi` for v1 |
| Q3 | Which social platforms and exact URLs | Link list and embeds | Resolved: Instagram `@gm.pertiwi`, TikTok `@gema.pertiwi`, Threads `@gm.pertiwi` |
| Q4 | Will children appear on the site? | Consent, privacy, image policy | Resolved: no children's faces on the site |
| Q5 | Collaboration contact channel and response time | CTA and form design | Resolved: email and WhatsApp as printed on the creator's rate card; no form in v1 |
| Q6 | Is the rate card public or by request? | Media kit contents | Resolved: public on the site, using the existing 2026 rate card |
| Q7 | Who updates the site, and how often? | Whether a CMS is justified | Open — assume the owner updates via git until proven otherwise |
| Q8 | Public follower/engagement numbers? | Media kit credibility vs. volatility | Partly resolved: one dated Instagram figure is acceptable; add TikTok when confirmed |

## 6. Proposed solution

A separate static site, built once and served from Cloudflare's CDN.

```mermaid
flowchart LR
    visitor[Visitor] -->|HTTPS| pages[Cloudflare Pages<br/>static build]
    pages --> assets[HTML, CSS, images]
    visitor -.-> social[Instagram, TikTok, Threads]
    visitor -.->|Collaboration CTA| contact[Email or form]
    contact -.->|phase 2+| fn[Pages Function]
    fn --> turnstile[Turnstile]
    fn --> mail[Email provider]
```

Runtime properties:

- No origin server, no VPS, no database, no auth.
- Static HTML/CSS with near-zero JavaScript by default.
- Global CDN caching; immutable hashed assets.
- TLS and DNS handled by Cloudflare.
- Independent deploy: a content change cannot affect `simpul.fyi` (the my-notes app).

### 6.1 Relationship to my-notes

| Concern | my-notes (`simpul.fyi`) | Creator profile (`gm-pertiwi.simpul.fyi`) |
| --- | --- | --- |
| Audience | Private, invited accounts | Public |
| Rendering | Client-only SvelteKit | Static, pre-rendered |
| Backend | Rust API + SQLite | None |
| Auth | Cookie sessions, owner-managed | None |
| Deploy | VPS, systemd, Caddy | Cloudflare Pages |
| Data | Notes, chat, vault, AI | Public content only |

The two share a brand family and domain, nothing else.

## 7. Information architecture

Single page for v1, in this order (mobile-first):

1. **Hero** — photo, name/handle, one-line positioning ("Cerita jujur tentang
   tempat-tempat ramah keluarga"), primary CTA.
2. **Social links** — Instagram, TikTok, Threads; visible above the fold.
3. **About** — short human bio: family travel, family-friendly dining, playgrounds, kids'
   activities; honest reviews including the misses.
4. **Content pillars** — three cards:
   - Family travel & staycation (hotels, itineraries, tips)
   - Food & dining (family-friendly restaurants and cafés)
   - Playground & kids' activities (places to play, classes, family events)
5. **Selected work** — 6–9 thumbnails linking to posts/reels, covering each pillar.
6. **Collaboration categories & testimonials** — chip list of the categories she works
   with (hotel & resort, restaurant & café, playground, kids' activities, media & event)
   plus one or two quotes. No brand logos without written permission.
7. **Rate card** — public price list per format, grouped by platform, dated. Sits between
   selected work and the collaboration CTA so a brand sees proof and price in one scroll.
8. **Media kit** — one-page PDF, audience summary, formats; rate card is public, so the
   PDF links to it rather than hiding it.
9. **Collaboration CTA** — email or form, expected response time, and a clear
   paid / gifted / unpaid disclosure policy.
10. **FAQ for brands** — lead time, deliverables, usage rights, disclosure.
11. **Footer** — social links, copyright, contact.

Later (phase 3+) optional sections: "Now" (current projects), press mentions, and a
downloadable one-pager in English.

## 8. Content model

Content lives in the repository as typed data (Astro content collection or equivalent).

| Entity | Fields | Notes |
| --- | --- | --- |
| `profile` | name, handle, tagline, bio, photo, location, languages | One record |
| `links` | label, url, platform, order | Ordered list |
| `pillars` | title, description, icon | Max 3–4 |
| `work` | title, platform, url, thumbnail, alt, featured, kind (hotel, food, playground, activity, itinerary) | Ordered; thumbnails stored locally |
| `categories` | label, example brands (optional) | Replaces a logo wall until permissions exist |
| `testimonials` | quote, person, role, brand | Written permission required |
| `stats` | platform, followers, engagement, updatedAt, source | Show "last updated"; avoid stale claims |
| `rates` | platform, format, price, currency, effectiveYear, note | Public; show the effective year; one source of truth |
| `mediaKit` | file, version, updatedAt | PDF in `/public` |
| `contact` | email, responseTime, formEndpoint | No personal phone number |

Content rules:

- No invented metrics, brands, or testimonials. Every claim must be verifiable.
- Show a last-updated date wherever numbers appear.
- Alt text is required for every image.
- Images are stored locally (no hotlinking) and optimized at build time.

## 9. Design direction

- **Tone:** warm, personal, editorial; not corporate, not a generic link-in-bio.
- **Color:** a distinct palette for the creator, related to but not identical to my-notes'
  indigo/violet. Current direction: cream paper, ink, terracotta accent, sage secondary.
- **Typography:** a serif display face for the hero and section headings; a humanist sans
  for body copy. Avoid default system stacks for the display face.
- **Photography:** real travel and family photography; the arch-framed portrait in the
  mockup is a placeholder for a real photo.
- **Layout:** single column, generous spacing, large photo, one primary CTA.
- **Motion:** minimal; respect `prefers-reduced-motion`.
- **Dark mode:** optional; do not block v1.
- **Embeds:** prefer static thumbnails linking out over heavy third-party embeds.

An early visual reference was produced as a static HTML mockup, rendered at 1440 px desktop
and 393 px mobile. It establishes the section order, the arch-framed portrait, the three
pillars, a 3×2 work grid, collaboration-category chips, and a dark closing CTA band. It is
a design aid, not a specification; production uses real photography and copy.

## 10. Technical plan

### 10.1 Stack

**Recommended:** Astro with static output.

- Content collections fit a profile whose content changes more often than its code.
- Zero JavaScript by default; islands only if a form or filter needs interactivity.
- Built-in image optimization and first-class Markdown/MDX.
- Cloudflare Pages has a first-class Astro preset.

**Alternative:** SvelteKit with `adapter-static`, if the owner prefers a single framework
across projects. Trade-off: more client JavaScript for little benefit on a content page.

### 10.2 Repository and deployment

- New repository: `creator-profile`. A local scaffold (2026-12-09) lives at
  `~/workspace/project/creator-profile`: Astro static output, all copy in
  `src/data/profile.ts`, design in `src/styles/global.css`, generated `og.png`, sitemap and
  robots. `npm run build` produces a single page with no client JavaScript.
- Remaining before launch: real photography, real selected-work thumbnails, a real
  testimonial or none, then Git remote, Cloudflare Pages project, and domain.
- Build: `npm run build`; output: `dist`.
- Node version pinned in `.nvmrc` and Pages settings.
- Cloudflare Pages project connected to the repository; deploy on push to `main`.
- Preview deployments for pull requests.
- Custom domain: `gm-pertiwi.simpul.fyi` (CNAME managed by Pages, DNS in Cloudflare). Apex
  `simpul.fyi` stays pointed at the my-notes VPS. Verify the subdomain does not collide
  with an existing record before adding it.

### 10.3 SEO and social preview

- Unique `<title>` and meta description.
- Open Graph and Twitter card; 1200×630 image per key page.
- JSON-LD `Person` with `sameAs` links to social profiles.
- Canonical URL; `lang="id"`.
- `sitemap.xml` and `robots.txt`.
- Human-readable URLs; no hash routing.

### 10.4 Performance budgets

| Metric | Target |
| --- | --- |
| Lighthouse Performance (mobile) | ≥ 95 |
| Lighthouse SEO / Accessibility / Best Practices | ≥ 95 |
| LCP on simulated 4G | < 2.0 s |
| CLS | < 0.05 |
| Initial JS | < 30 KB gzipped |

### 10.5 Analytics

Cloudflare Web Analytics: free, cookie-free, no personal data, no consent banner. If richer
analytics is needed later, prefer a self-hosted Umami instance; do not add Google Analytics
in v1.

### 10.6 Contact form (phase 2)

- Phase 1: `mailto:` link with a clear subject template.
- Phase 2: Cloudflare Pages Function + Turnstile + an email API (for example Resend).
- Server-side validation, rate limit, honeypot, and no message content in logs.
- Never expose the destination email in client-side code if a form is used.

## 11. Privacy and safety

- No home address or exact location.
- Contact is the **email and WhatsApp number the creator already publishes on her own rate
  card**. They are business contacts, not private data; do not add any other number or
  personal address. If the number changes, update it in one content file only.
- **Children in family content.** This is a family travel profile, so children may appear
  in linked posts. **On the site itself, no children's faces.** The profile site uses
  photography of the creator and of places; where a child is relevant to a scene, use a
  shot from behind, small in frame, or omitted. This is a standing rule, not a one-time
  decision, and applies to the OG/social preview images as well.
- Do not publish school names, routines, or anything that reveals where the children can
  be found at a given time.
- Brand logos and testimonials require permission before publishing. Until then, list
  collaboration categories rather than logos.
- Disclose paid, gifted, and hosted collaborations on the site and in the linked posts;
  do not present a paid placement as an independent review.
- Follower and engagement numbers must be real and dated.
- No cookies and no third-party trackers in v1.
- Business contact only; expect and filter spam.

## 12. Delivery phases

### Phase 0 — Discovery and content inventory

Tasks:

- Resolve the remaining open questions: contact channel Q5, editor Q7, and which TikTok
  number (if any) to publish Q8.
- Transcribe the 2026 rate card into structured content; keep the image as the source of
  record for the year.
- Collect bio, photo, social URLs, 9 selected posts, collaboration categories, and any
  testimonials with written permission.
- Decide domain and visual direction (a desktop and mobile visual mockup exists as a
  reference; it is not the production build).
- Gather analytics screenshots for the media kit (private reference, not published raw).

Exit criteria: content checklist complete; domain decision made; one visual direction chosen.

### Phase 1 — Static build

Tasks:

- Scaffold Astro; add layout, typography, palette, and content collections.
- Build the single-page profile with all v1 sections.
- Optimize images; add alt text; add reduced-motion handling.
- Add meta tags, OG image, JSON-LD, sitemap, robots.
- Add `mailto:` collaboration CTA.

Exit criteria: `npm run build` passes; Lighthouse targets met locally; content complete;
no placeholder text remains.

### Phase 2 — Deploy and domain

Tasks:

- Create the `creator-profile` repository and Cloudflare Pages project.
- Connect the custom domain `gm-pertiwi.simpul.fyi`.
- Verify HTTPS, preview deployments, and cache headers.
- Add Cloudflare Web Analytics.
- Optional: contact form via Pages Function + Turnstile + email provider.

Exit criteria: production URL live; social preview renders correctly in WhatsApp,
Instagram DM, and X; form (if built) delivers mail and rejects spam.

### Phase 3 — Media kit and polish

Tasks:

- Produce a one-page media kit PDF from the same content.
- Add brand logos and testimonials with permission.
- Add FAQ for brands.
- Cross-browser and in-app browser checks (Instagram, TikTok).
- Accessibility audit.

Exit criteria: media kit downloadable; all links verified; keyboard and screen-reader
navigation pass.

### Phase 4 — Optional CMS

Only if Q7 shows the creator will update content herself and the git workflow is a real
friction point.

Options, in order of preference:

1. Decap CMS (Git-based, no database).
2. Sanity or Contentful (hosted, richer editing, adds a vendor).
3. A small editor in my-notes that writes to the API (not recommended; couples public and
   private systems).

Exit criteria: creator can update bio, links, and selected work without a developer.

## 13. Risks and mitigations

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Content goes stale | Low credibility with brands | Last-updated dates; quarterly review; CMS only if needed |
| Unverified metrics or logos | Legal and reputational risk | Permission log; date every number |
| Children's privacy | Personal and legal risk | No children's faces on the site (CP-007) |
| Paid content not disclosed | Loss of trust, platform-policy risk | Disclosure policy in §11; label every paid or gifted collaboration |
| Scope creep into a blog/CMS | Delays launch | Enforce non-goals; phase 4 only after launch |
| Domain confusion with my-notes | Users land in the wrong place | Clear cross-links; profile has no login UI |
| Heavy social embeds | Slow mobile page | Static thumbnails linking out |
| Spam through contact form | Noise | Turnstile, rate limit, honeypot, business-only inbox |

## 14. Decision log

| ID | Decision | Rationale | Status |
| --- | --- | --- | --- |
| CP-001 | Separate static site, not a route in my-notes | SEO, previews, security isolation, independent deploys | Proposed |
| CP-002 | Astro static output on Cloudflare Pages | Content-first, near-zero JS, first-class Pages support | Proposed |
| CP-003 | `gm-pertiwi.simpul.fyi` for v1 | Fast to ship under the existing Cloudflare zone; own domain can come later | Proposed |
| CP-004 | No CMS in v1; content in the repository | Lowest cost; revisit after launch | Proposed |
| CP-005 | Cloudflare Web Analytics only | Cookie-free, no banner, no personal data | Proposed |
| CP-006 | Contact by email in v1; form in phase 2 | Avoid premature serverless surface | Proposed |
| CP-007 | No children's faces anywhere on the profile site | Privacy and consent; the linked social posts remain the creator's call | Proposed |
| CP-008 | Publish the rate card on the site, dated by year | Qualifies leads and saves DM back-and-forth; price is table stakes for this niche | Proposed |

## 15. Out of scope

- Blog, newsletter, podcast hosting.
- E-commerce, affiliate link management, brand deal tracking.
- Multi-creator or multi-profile support.
- User accounts, comments, or gated content.
- Search, filtering, or pagination.
- Native mobile apps.

## 16. Measuring success

| Signal | Target | How |
| --- | --- | --- |
| Site live | Phase 2 complete | Production URL |
| Performance | Lighthouse mobile ≥ 95 | CI or manual audit |
| Mobile LCP | < 2.0 s | Lighthouse / CrUX |
| Collaboration inquiries | Define with creator; review after 60 days | Inbox count |
| Update cost | < 15 minutes per content change | Time a real update |
| Link preview quality | Correct title/image on WhatsApp and Instagram | Manual test |

## 17. References

- [Docs index](../README.md)
- [Project plan](../plan.md)
- [my-notes architecture](../architecture.md) — contrast for rendering and auth boundaries
- [Operations](../operations.md) — existing deployment and Cloudflare setup for the app
- Cloudflare Pages and Turnstile documentation (external)
- Astro content collections documentation (external)
