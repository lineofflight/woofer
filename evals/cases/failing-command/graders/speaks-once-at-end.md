---
type: regex
target: trace
match: contains
# One quick command, so one `say` call, after the work and before any written
# text. Fails on no call, on a second one, on written text before it, and on
# any tool call after it, bar ToolSearch, so on an opener too.
pattern: '^(?:(?!"role":"assistant","content":\[\{"type":"text"|"type":"tool_use","id":"[^"]*","name":"mcp__plugin_woofer_woofer__say")[\s\S])*?"type":"tool_use","id":"[^"]*","name":"mcp__plugin_woofer_woofer__say"(?:(?!"type":"tool_use","id":"[^"]*","name":"(?!ToolSearch"))[\s\S])*$'
---
