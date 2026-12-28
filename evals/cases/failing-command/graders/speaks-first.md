---
type: regex
target: trace
match: not_contains
# Speaks before it writes, and opens, if it does, before it works. Fails on
# any written text before the first `say` call, or when there is none, and,
# where Claude speaks twice, on any tool call before the first, bar the
# ToolSearch that loads `say`. One call, after the work, is fine.
pattern: '^(?:(?!"name":"mcp__plugin_woofer_woofer__say")[\s\S])*?(?:"role":"assistant","content":\[\{"type":"text"|"type":"tool_use","id":"[^"]*","name":"(?!mcp__plugin_woofer_woofer__say"|ToolSearch")(?:[\s\S]*?"type":"tool_use","id":"[^"]*","name":"mcp__plugin_woofer_woofer__say"){2})'
---
