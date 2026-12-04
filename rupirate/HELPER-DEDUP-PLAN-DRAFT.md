# Helper dedup plan — DRAFT (Phase 0.5, worker W6)

**Status:** proposal only — no package code was changed. For the coordinator to
fold into the Phase 0.5 report.
**Source:** Phase 0 report §4 (Duplicated utilities), verified against the
actual implementations on 2026-12-03. All file:line citations below were read
directly; `diff` was run on the function bodies.

## 1. What was compared

| Helper | Copies found | Files |
|---|---|---|
| XML escaping | 4 named copies (+ 2 more found, §2.3) | see §2 |
| `percent_decode` | 2 copies, byte-identical body | see §3 |
| `constant_time_eq` | 4 copies — **out of scope here** | Phase 0.5 brief already directs replacing these with the `subtle` crate; not analysed in this draft |

## 2. XML escaping — NOT all identical

There are two names for the same job, and three distinct behaviours.

### 2.1 The four named copies

| # | Crate / function | Location | Visibility | Escapes | Control chars | Impl |
|---|---|---|---|---|---|---|
| A | `rupirate-simple-excel` / `xml_escape` | `rupirate-simple-excel/src/lib.rs:295-300` | private `fn` | `& < > "` (4) | passed through | chained `.replace()` |
| B | `rupirate-spreadsheet-ods` / `xml_escape` | `rupirate-spreadsheet-ods/src/lib.rs:156-161` | private `fn` | `& < > "` (4) | passed through | chained `.replace()` |
| C | `rupirate-og-image` / `escape_xml` | `rupirate-og-image/src/og_image.rs:482-499` | `pub fn` | `& < > " '` (5, incl. `&apos;`) | **stripped** (all C0 controls except `\t`, `\n`, `\r`) | per-char loop |
| D | `rupirate-sitemap` / `escape_xml` | `rupirate-sitemap/src/sitemap.rs:283-296` | `pub fn` | `& < > " '` (5, incl. `&apos;`) | passed through | per-char loop |

**Identity results (verified with `diff` on the extracted bodies):**

- **A ≡ B: identical.** Same name, same four `.replace()` calls in the same
  order (`&` first, so no double-escaping), same behaviour on every input.
- **C vs D: differ in exactly one respect** — control-character handling.
  C strips NUL and other C0 controls (comment at
  `rupirate-og-image/src/og_image.rs:479-481`: "not valid in XML 1.0");
  D passes them through unchanged. On all other inputs C ≡ D.
- **A/B vs C/D: differ in two respects** — (1) `'` is left literal by A/B
  but escaped to `&apos;` by C/D; (2) control characters are passed through
  by A/B but stripped by C only.

### 2.2 Call sites and test coverage (why the differences matter)

| Copy | Call sites | Test coverage of the escaper |
|---|---|---|
| A | Sheet name into a double-quoted attribute (`rupirate-simple-excel/src/lib.rs:264`, inside `name="..."` in `xl/workbook.xml`); cell text into `<t>` element text (`:331`) | No direct test of `xml_escape`. Round-trip tests (`:361-467`) use ordinary rows; a `&`/`<` round-trip exists (`"a & b"`, `"<tag>"`) but no `'`, no control chars |
| B | Sheet name into a double-quoted attribute (`rupirate-spreadsheet-ods/src/lib.rs:169`, inside `table:name="..."`); cell text into `<text:p>` (`:181`) | No direct test of `xml_escape`. Round-trip tests (`:394-494`) use ordinary rows only |
| C | SVG title/subtitle lines into `<text>` element text (`rupirate-og-image/src/og_image.rs:238,250`) | Direct test `escapes_xml` (`:626-632`): asserts `& < > "` escaping **and** `escape_xml("ok\0null\u{0001}ed") == "oknulled"` — the only control-char test in the workspace |
| D | `<loc>` / `<lastmod>` element text (`rupirate-sitemap/src/sitemap.rs:241,243,324,326`) | No direct test of `escape_xml`. `escapes_ampersands_in_urls` (`:356-361`) covers `&` only, via `to_xml()` |

**Security / correctness notes:**

1. **Control characters (A, B, D):** NUL and most C0 controls are illegal in
   XML 1.0. A cell / sheet name / URL containing one produces XML that a
   strict parser rejects (A/B) or a malformed sitemap (D). C is the only
   copy that is correct here. This is user-controlled input in all four
   crates (spreadsheet cell contents, page titles, sitemap URLs), so it is
   Tier 3-relevant: a hostile string can already break the generated XML
   in A, B, D.
2. **Apostrophe (A, B):** leaving `'` literal is safe in element text and
   in double-quoted attributes — which is exactly how A and B use it today
   (sheet name in `name="..."`, cells in element text). It is **not** safe
   if the output is ever reused in a single-quoted attribute. Low risk
   today, latent risk if call sites change.
3. **No copy double-escapes:** A/B escape `&` first; C/D handle `&` as a
   single-char mapping. All four are correct on `&`.

### 2.3 Two more XML/HTML escapers Phase 0 did not list (bonus finding)

| # | Crate / function | Location | Behaviour |
|---|---|---|---|
| E | `rupirate-feed` / `escape` | `rupirate-feed/src/feed.rs:257-270` | `pub fn`, escapes `& < > " '` (5), **no** control stripping — behaviourally **identical to D** (sitemap), modulo the name. Callers: RSS/Atom title, link, description, guid, author (`:108-110,114-121,140,143`). Covered indirectly by `rss_escapes_and_dates` (`:290-298`, `&`/`<` only). Not re-exported at crate root (`rupirate-feed/src/lib.rs` has no `escape` re-export). |
| F | `rupirate-scramble` / `html_escape` | `rupirate-scramble/src/ui.rs:35-47` | private `fn`, escapes `& < > "` (4), no control stripping — behaviourally **identical to A/B** on escaping. Context is **HTML** (Scalar API-reference page title/URL), not XML. Recommend keeping it separate from any XML helper, or folding it in only with an explicit "same rules, HTML use" note. |

So the true count is **6 escaping sites in 6 crates**, not 4 in 4 — but they
collapse to **3 distinct behaviours**: {A, B, F} → 4-char set, no stripping;
{D, E} → 5-char set, no stripping; {C} → 5-char set + control stripping.

### 2.4 Options

**Option 1 — One shared internal helper crate (recommended).**
Create a small internal crate (e.g. `rupirate-util` — **name TBD: the brand
rename is still undecided, do not mint a new `rupirate-*` crate name until
the brand is picked**) exposing one canonical `escape_xml`, with the
**C (og-image) behaviour as canonical**: 5-char set + C0-control stripping
(it is the strictest, the only one valid for XML 1.0 on all inputs, and the
only one with a control-char test). Keep the existing public names as
thin deprecated re-exports where they are public today
(`rupirate-og-image`, `rupirate-sitemap`, `rupirate-feed`) so downstream
users do not break; the two private copies (A, B) just switch to the
import. Fold E (feed) in; leave F (scramble, HTML) out or fold in with a
documented note — do not silently relabel an HTML escaper as XML.
- *Pros:* one behaviour to audit/fix; fixes the invalid-XML hole in A, B,
  D, E in one place; matches the Phase 0 recommendation.
- *Cons / risks:* first inter-package dependency in the workspace (Phase 0:
  "zero inter-package dependencies") — sets a precedent for versioning,
  publishing, and workspace layout that needs a coordinator decision;
  behaviour change for A/B/D/E (apostrophes now `&apos;`, controls now
  stripped) — output-visible, needs golden-output / round-trip tests
  updated or added; new crate name blocked on the brand decision.
- *Effort:* **S (~0.5–1 day)** for the 4 named copies + feed (new crate
  skeleton, move function + its test, rewire 5 crates, add a shared test
  vector incl. `'`, NUL, `\u{1}`, `\t`/`\n` preservation, run full
  workspace tests). **+0.5 day** if scramble is folded in and its HTML
  page re-verified.

**Option 2 — Documented copy rule with shared test vectors.**
No new crate. Each copy stays, but a short doc (e.g. in the workspace
`README.md` or a `docs/` note) declares the canonical behaviour (C's
rules), requires every copy to carry the same test vector file, and
requires a fix in one copy to be applied to all copies with a checklist
entry. A/B/D/E would each be individually upgraded to C's rules.
- *Pros:* no new crate, no brand-name blocker, no inter-package dependency
  precedent, no publish story to decide.
- *Cons:* copies can still drift (the exact failure mode Phase 0 flagged);
  enforcement is by discipline only; the invalid-XML hole must be fixed
  5 times, and a future fix risks being applied to only some copies.
- *Effort:* **XS–S (~0.5 day)**: write the rule + one shared test-vector
  list, upgrade A/B/D/E to C's rules, add the vector as a test in each of
  the 5 crates, run workspace tests.

**Option 3 — Leave as-is.**
- *Pros:* zero work, zero behaviour change.
- *Cons:* the known invalid-XML hole (control chars in A/B/D/E) stays;
  the next escaper bug is fixed in one place only. Only defensible if the
  team accepts that spreadsheet cells / sitemap URLs never contain control
  characters — which cannot be guaranteed for user-controlled input.
- *Effort:* **0**.

**Recommendation: Option 1** (shared internal helper crate, C's behaviour
canonical), **once the brand name is picked** — the brand decision is the
only blocker. If the brand decision slips, do **Option 2 as an interim
step**: upgrade A/B/D/E to C's rules now with the shared test vector, so
the invalid-XML hole is closed everywhere; the later move to a shared
crate then becomes a pure move with no behaviour change.

## 3. `percent_decode` — byte-identical

| # | Crate / function | Location | Visibility |
|---|---|---|---|
| G | `rupirate-query-builder` / `percent_decode` | `rupirate-query-builder/src/params.rs:204-231` | `pub fn` (reachable as `rupirate_query_builder::params::percent_decode`; **not** re-exported at crate root — `rupirate-query-builder/src/lib.rs` re-exports only `FilterOp, FilterValue, QueryParams, SortDir` from `params`) |
| H | `rupirate-site-search` / `percent_decode` | `rupirate-site-search/src/http.rs:25-52` | private `fn` |

**Identity result (verified with `diff` on the extracted bodies): the two
bodies are byte-identical.** The only textual difference in the extracted
ranges is the `pub` keyword on G and the trailing `#[cfg(test)]` lines that
follow G's function. Same algorithm, same edge cases, same bugs (below).

**Behaviour (shared by both copies):**

- `%XX` → byte, `+` → space, anything else literal; result via
  `String::from_utf8_lossy` (invalid UTF-8 becomes U+FFFD).
- Trailing/incomplete `%` (e.g. `"a%4"`, `"a%"`) is left literal — the
  guard `i + 2 < bytes.len()` (`params.rs:210`, `http.rs:31`) fails and the
  `%` is pushed as-is, then the following chars are reprocessed literally.
- Invalid hex (e.g. `"%ZZ"`) is left literal the same way.
- `%00` decodes to NUL, which is then kept in the `String` (no stripping
  — contrast with og-image's `escape_xml`, which strips NUL on the way
  out; a decoded NUL can flow into a search query or a filter value).
- `+` → space is correct for `application/x-www-form-urlencoded` query
  components — which is how both call sites use it — but would be wrong
  for a path segment. Neither call site decodes a path, so this is fine
  today; worth a doc comment on the shared copy so a future path use does
  not inherit the assumption silently.

**Call sites and test coverage:**

| Copy | Call sites | Test coverage |
|---|---|---|
| G | Query-string keys **and** values (`rupirate-query-builder/src/params.rs:113-114`) | `percent_decoding_works` (`:279-289`: `+` → space, `%26` → `&`); plus a proptest `fuzz_query_string_parse_never_panics` (`:302-309`) over arbitrary strings |
| H | Only the `q` query-param **value** (`rupirate-site-search/src/http.rs:16`); keys are never decoded, only the first `q` is taken | **No test at all** for `percent_decode` in site-search (tests in `rupirate-site-search/src/search.rs:327-368` cover the index, not the HTTP layer) |

**Options:**

- **Option 1 — Shared helper (recommended, same crate as §2.4 Option 1).**
  Put `percent_decode` in the same new internal util crate as
  `escape_xml`. One function, two call sites, one test suite. Keep G's
  `pub` path as a deprecated re-export for compat.
  *Effort:* **XS (~1–2 hours)** on top of the crate existing — it is a
  pure move plus adding the missing site-search tests.
- **Option 2 — Copy rule (interim / standalone).** Document the canonical
  behaviour (this section), add H's missing tests (copy G's
  `percent_decoding_works` vector plus trailing-`%`, invalid-hex,
  invalid-UTF-8, `%00` cases), and note the `+`-is-query-only caveat.
  *Effort:* **XS (~1 hour)**.
- **Option 3 — Leave as-is.** The copies are identical today and the
  function is small; drift risk is low but the shared edge cases (notably
  `%00` → NUL kept) would then be fixed, if ever, in one place only.
  *Effort:* **0**.

**Recommendation: fold into the same shared-util decision as §2.4**
(one crate, two helpers) — a separate crate per helper would be worse
than the duplication. If the shared crate is deferred, do Option 2 now:
the one-hour cost buys the missing site-search tests and a written record
of the shared edge cases.

## 4. Suggested sequencing (for the coordinator)

1. **Brand decision first** — it blocks minting the shared crate's name.
   (Do not create a `rupirate-*` util crate under a name that will be
   renamed.)
2. **Interim (no brand needed, ~1 day total):** Option 2 for both helpers
   — upgrade A/B/D/E to C's XML rules with the shared test vector, add
   H's missing `percent_decode` tests, document the `+`-is-query-only
   caveat. This closes the known invalid-XML hole everywhere.
3. **Then (brand decided, ~0.5–1 day):** move both helpers into the shared
   internal crate (Option 1), keep public names as deprecated re-exports,
   delete the copies, run the full workspace test suite.
4. **Explicitly out of scope for this plan:** `constant_time_eq` ×4
   (separate `subtle`-crate direction per the Phase 0.5 brief) and any
   other helpers found later — if more duplicates surface during Step A,
   add them to the copy-rule doc rather than growing this plan.

## 5. Effort summary

| Item | Recommended option | Effort |
|---|---|---|
| XML escaping (4 named + feed) | Shared crate (C's rules canonical); Option 2 interim | S, ~0.5–1 day (+0.5 day if scramble folded in) |
| `percent_decode` (2 copies) | Same shared crate; Option 2 interim | XS, ~1–2 hours |
| **Total** | | **~1–1.5 days** (interim + shared crate, sequential) |

## 6. Evidence notes

- `diff` of A vs B bodies: identical. `diff` of G vs H bodies: identical
  except the `pub` keyword (and trailing test-module lines in G's file).
- C vs D compared by reading both functions in full
  (`rupirate-og-image/src/og_image.rs:482-499`,
  `rupirate-sitemap/src/sitemap.rs:283-296`); the only difference is the
  control-character arm in C.
- E (feed) compared by reading `rupirate-feed/src/feed.rs:257-270`; its
  5-char char-loop matches D exactly.
- F (scramble) compared by reading `rupirate-scramble/src/ui.rs:35-47`;
  its 4-char char-loop matches A/B's escaping behaviour.
- No inter-package dependencies exist today (workspace-wide `Cargo.toml`
  grep for `rupirate-*` path/version deps returns nothing), so a shared
  crate is a new precedent, not a continuation.
- `quick-xml 0.42` is already a dependency of `rupirate-spreadsheet-ods`
  only (`rupirate-spreadsheet-ods/Cargo.toml:14`); it was **not** evaluated
  as an alternative escaper source — the coordinator may want a worker to
  check whether its escape API covers the C-rules behaviour before minting
  a new crate, but depending on a full XML parser crate just for escaping
  in 5 crates would need its own justification.
