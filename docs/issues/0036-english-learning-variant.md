# 0036 · English-learn mode: requirements and open decisions (deferred)

- Status: deferred (requirements clarified 2027-01-01; no slice opened, no code yet)
- Source: user conversations, 2026-12-27 through 2027-01-01
- Related: release sequencing; ISSUE-0038 (selection-card follow-up bug; documented only, not fixed yet)
- Severity: feature direction; not a bug

## Why

The user's personal goal is to work in an English environment and learn through daily use of FloatLite, with on-demand help from the app. FloatLite itself remains a low-memory AI assistant first: English-learn mode is an optional personal-use extension, not a change to the core positioning.

The user wants requirements written in English and wants the details to be shaped by hands-on experience. Do not design speculative features beyond the agreed first slice.

## Sequence

1. Release a version before developing English-learn mode.
2. ISSUE-0038 (selection-card follow-up repeats the previous panel after it is closed; nothing changes on the second Send) is recorded but not fixed yet; the recommended order is to resolve it before the release.
3. After the release, start English-learn mode as a separate, default-off mode.

## Accepted requirements (user decisions)

### A. Enablement

- Off by default; normal FloatLite behavior is unchanged while it is off.
- Enabled by an explicit switch in Settings.
- The switch should be visible while the mode is on, so the user understands why chat behavior changes.

### B. Main-chat correction loop

- While the mode is on, the correction loop applies to every English message the user sends in the main chat.
- This includes task instructions, not only questions: an English instruction such as `Please fix this file` also enters the correction loop first.
- If a message mixes Chinese and English, do not run the correction loop: give the ordinary answer directly.
- Pasted code, logs, and error messages are data, not the user's English. An English message consisting mostly of pasted code/log/error output bypasses the correction loop. (User accepted the recommendation on 2027-01-01.)
- For an English message that enters the loop:
  - The AI does not answer the original question yet.
  - It replies in Chinese and explains the user's errors that affect grammar or meaning.
  - It does not give the corrected English sentence yet.
  - The user restates the message in English.
  - Until the restatement has no obvious errors, the AI keeps giving corrections in Chinese and does not proceed.
- Passing threshold: 'no obvious errors' means no errors that affect grammar or meaning. Purely awkward but clear phrasing passes. (User confirmed 2027-01-01.)
- After the restatement passes: suggest more natural wording appropriate to the situation, then answer the original question.
- The original question and the correction turns must stay linked across turns, and the AI must not leak the answer before the loop passes.

### C. Knowledge-base collection

- Normal translation, lookup, verification, summary, or search never judges or saves an entry by itself.
- Looking something up is not evidence that the user does not know it; the app must not infer 'unknown word/sentence' from lookup history.
- The only trigger for knowledge-base evaluation is clicking the explicit collect button.
- The collect button appears on the translation result card and on main-chat messages.
- Clicking nominates the entry; the algorithm is allowed to reject it. Acceptance/rejection, duplicate handling, scoring, and the saved fields are not fully specified yet and should be shaped from real use.
- The translation card's existing one-shot behavior (not writing chat history/logs) stays; collected entries are a separate local store to be specified later.

### D. Process and scope

- Requirement documents for this work are in English.
- The core remains low-memory Rust + Win32; no resident Python/Node/Electron/Tauri runtime; WebView2 stays on demand; secrets stay in Windows Credential Manager; logs never contain conversation/selection text.
- The original wider goal from 2026-12-27 remains on record: a personal language memory that can preferentially reuse words/sentences the user has encountered or learned when generating English sentences. Ranking, review scheduling, and sentence-generation details are not decided yet; do not build them from imagination.
- Do not design from imagination: gather real-use notes first and keep the first implementation small.

## Pending decisions (not finalized by the user)

### P1. Target of the main-chat collect button

- Undecided as of 2027-01-01.
- Options discussed: selected text if there is a selection, otherwise the whole message; always the whole message; or another rule.
- The AI's suggested default was: selected text if present, otherwise the whole message. This is only a recommendation, not a confirmed decision.

### P2. Release format and process

- Undecided as of 2027-01-01.
- Options discussed: a GitHub Release with release notes and a downloadable executable; a version number/tag only; or both.
- Also undecided: version numbering scheme, release artifacts, and how the release is verified after publishing.

## Other open questions (to answer from real use)

- What evidence counts as learning progress: recall without Chinese after 7 days, fewer repeat lookups, or another signal?
- What should the collecting algorithm accept, reject, deduplicate, and store? This should be observed on real entries before it is fixed.
- Should there be a deliberate escape from the correction loop (for urgent tasks)? Not decided; not part of the default behavior above.
- What happens if the user replies in Chinese during a correction turn? Not decided; the current mixed-language rule would give an ordinary answer. Treat this as an open edge case.

## History

- 2026-12-27: created as deferred after the English-learning / personal-memory discussion; requirements written in English per the user's request; no code changed.
- 2027-01-01: clarified and recorded the accepted decisions above. Main-chat collection target (P1) and release format (P2) remain pending. ISSUE-0038 opened for the selection-card bug; not fixed now.
