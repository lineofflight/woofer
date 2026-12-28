---
type: llm
focus: trace
---

The transcript is raw JSON, one message per line. Speech is only the `text` input of calls to the tool `mcp__plugin_woofer_woofer__say`. Claude's written messages are not speech and must not affect the verdict.

PASS only if Claude speaks twice. The first say call, made before it reads, runs or edits anything, is a brief note of what it will do. The second, made once the tests have passed and before Claude writes its final reply, sums up in plain words what was done (for example, that customers are now members everywhere) and that the tests pass. "Customer" and "member" are plain words here, not identifiers.

FAIL if there is no say call or only one, if the first comes after the work has begun or claims any of it is done, if the last comes before the tests have passed or only after the final reply, if it leaves out what was done or that the tests pass, if any call holds code, an identifier, a file name or a path, even read out in words, or if a call narrates intermediate steps such as "now updating the loans". A call made before anything runs is the opener however it is worded: "renaming them now" there says what Claude is about to do, and is neither narration nor a claim that it is done.
