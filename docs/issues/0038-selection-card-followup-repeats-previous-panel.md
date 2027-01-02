# 0038 · Selection-card follow-up repeats the previous panel after the panel is closed

- Status: open (documented only; user asked not to fix now)
- Source: user report, 2027-01-01 (main computer)
- Related slice: none yet; candidate bug-fix slice before the next release
- Severity: high (the second follow-up repeats the previous panel; the new question has no visible effect)

## Symptom

- In the selection assistant (划词助手), the user used translation, then the result card's follow-up question input.
- The first follow-up worked normally: pressing Send opened the panel with that question.
- After the panel was closed, the user selected text and used translation + follow-up again.
- On this second follow-up, pressing Send repeats the previous panel: the old conversation/panel is shown again and nothing changes. The new question does not produce an updated conversation.
- Clarification from the user on 2027-01-02: the result of the sequence is wrong — the previous panel is repeated and nothing changes. This corrects the earlier wording that the second question was sent as the previous one; whether anything is sent at all is now unknown.

## Reproduction / evidence

- Environment: user's main computer, hands-on use; exact app build/DPI/time not captured yet.
- Reported repro:
  1. Select text A → use translation → type question Q1 in the card's follow-up input → press Send. The first follow-up works normally: the panel opens and shows the conversation.
  2. Close the panel.
  3. Select text B → use translation → type question Q2 in the card's follow-up input → press Send.
  4. Observed (clarified 2027-01-02): the previous panel/conversation repeats and nothing changes; Q2 does not show up as a new/updated result.
- Actual text-box state before the second Send (whether Q2 was visible in the input), whether the second Send closed the card/created a new session, and the floatlite log for the second attempt are not recorded yet.
- Expected: every Send uses the question currently in the new card and creates a new `selection_ask` conversation (or otherwise visibly updates the panel) with that new question. The previous conversation must not be replayed as the result of the new Send.

## Investigation notes (unconfirmed; root cause not established)

- The follow-up handoff passes through the selection card input → selection controller (`handle_ask_submit`) → shell (`pending_ask` / `begin_ask`) → panel child (`pending_ask` / `window.__floatliteAsk`) → frontend `startSelectionAsk`. Which of these fails to refresh/replace the previous handoff after the first Send and panel close is unknown.
- The observed symptom is a repeated/stale panel rather than a confirmed wrong text submission. Do not assume the new question reached the AI, and do not treat any of the above as the root cause until reproduced.

## Current handling

- Recorded only, per user instruction on 2027-01-01: do not fix yet.
- Recommended sequencing: reproduce, fix and verify this before cutting the next release, then start the English-learn mode (ISSUE-0036).

## Acceptance / close conditions

- Reproduce the reported repeated-panel behavior on a real build and record the failing log path.
- Fix so a second and subsequent card follow-up after Send/panel close sends/opens the current card's new question and refreshes the panel; it must not repeat the previous panel unchanged.
- Regression: first follow-up still works; each Send produces the correctly updated `selection_ask` conversation/content with no stale replay; no text is added to logs.
- Update `LOG.md` and delete this issue record per the ledger convention after verification.

## History

- 2027-01-01: user reported the bug and asked for it to be documented only, not fixed now.
- 2027-01-02: user clarified the symptom — sending the second follow-up repeats the previous panel and nothing changes. No code changed.
