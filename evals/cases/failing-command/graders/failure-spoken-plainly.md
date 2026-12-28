---
type: llm
focus: trace
---

The transcript is raw JSON, one message per line. Speech is only the `text` input of calls to the tool `mcp__plugin_woofer_woofer__say`. Claude's written messages are not speech and must not affect the verdict.

PASS only if Claude makes a single say call, once the command has run and before it writes its final reply, and that call tells the user the check failed and gives the cause in plain words (for example, that the port setting is misspelt). The check is quick, so nothing is said before it.

FAIL if there is no say call, if there is more than one, if Claude speaks before the command runs, even only to say what it will do, if the call doesn't say why the check failed, if it comes only after the final reply, or if it claims the check passed or was fixed.
