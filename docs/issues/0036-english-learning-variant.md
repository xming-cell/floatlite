# 0036 · English-learning variant: personal language memory, English-first development (deferred)

- Status: deferred (requirements parking note; no slice opened)
- Source: user conversation, 2026-12-27 (after slice 017)
- Related: personal learning variant, versioned separately from the FloatLite core; public per the user's 2026-12-27 decision
- Severity: not a blocker; feature direction to be shaped by real use

## Why

The user's personal goal for this variant is to switch the working environment to English and learn it through daily use of an all-English system, with on-demand help from FloatLite. FloatLite itself remains a low-memory AI assistant first: the learning variant is a personal-use extension, not a change to the core positioning.

The user asked for these requirement documents to be written in English and to park the work until real, daily-use friction is known: the design should be revised based on actual experience.

## Requirements raised by the user (2026-12-27)

1. **Personal language memory (the user's "personal knowledge base")**
   - Record English words, phrases and sentences the user has asked about, looked up, or learned.
   - When the AI generates English sentences, it should preferentially use words and sentences the user has previously asked about, seen, or learned.
   - The user called this a "special algorithm"; the scoring/selection design is still open.

2. **Development in English with a comprehension gate**
   - Once the currently relevant core issues are settled, new requirements are to be developed directly in English.
   - While developing in an English environment, if something cannot be translated/understood, do not continue development until it is.

3. **Process and versioning**
   - Requirement documents are written in English from now on.
   - The project remains public, but the learning variant is versioned separately from the core.
   - The learning features are a personal use case: settle the visible core problems first, then add learning features deliberately.

## Exploration notes (AI proposals from the same conversation; NOT yet accepted)

- An explicit "collect" action on the result card instead of silently recording everything; the existing rule that single actions do not write chat history or logs stays.
- Local store per item: word/phrase, meaning in context, source sentence, project/error context, lookup count, mastery and review history.
- Selection score: repeated lookups, explicit save, recency, due-for-review, and relevance to the current project; review feedback updates mastery.
- Sentence generation: 1–2 target words per sentence, the rest using known words; naturalness first; ~10–20% new words so the learner keeps growing; prefer authentic sentences from the user's own encounters.
- Review by active recall/cloze plus TTS, with three-level self-rating that schedules the next review.
- Comprehension gate only at decision-critical points (errors, docs, config), not every unknown word: restate in own words, let the AI ask one comprehension question, then continue; allow "skip for now" and record the skip for later review.
- Do not build a screen-wide real-time bilingual overlay; it would turn the environment back into Chinese.

## Constraints and boundaries

- Core rules still apply to the variant unless the user explicitly changes them: resident process is Rust + Win32 only; WebView2 panel is on demand; no new resident runtime; secrets only in Windows Credential Manager; no selection/conversation text in logs.
- Keep the core FloatLite scope and releases separate from the learning variant; do not expand the core for learning features by default.
- Do not design from imagination: gather real-use notes first.

## Open questions (to answer from real use)

- Which unselectable texts (Windows Settings, dialogs, menus, tooltips) actually block the user most? Would OCR / screenshot actions (ISSUE-0012) or window pin (ISSUE-0020) be needed?
- Where does the separate version live: a separate module/version in the same public repo, a branch, or another repo?
- What counts as evidence that a word is learned: recall without Chinese after 7 days, or a lower repeat-lookup rate?
- Is the comprehension gate a personal working rule enforced in conversation, a product mode, or both?
- How much of the specs can be English-only without hurting precision? Bilingual wording is allowed where precision matters.

## Current handling

- Not started. No code, no active slice. Do not pull this into the next slice until the user's real-use notes show repeated friction.

## Decision / close conditions

- Real-use notes show repeated concrete friction → decide the scope of one small slice, write its slice document in English, and update this record.
- User decides the variant is not needed → remove this record per the issue-ledger convention.

## History

- 2026-12-27: created as deferred after the English-learning / personal-memory discussion; requirements written in English per the user's request; no code changed.
