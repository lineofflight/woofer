---
type: regex
target: trace
match: contains
# Slow work, so two `say` calls: an opener before any written text or tool
# call, bar the ToolSearch that loads `say`, and a closing one once the work is
# done, before the final reply. Fails on none, one or three, on a late opener,
# on a closing call with more work after it, and on one with no reply after it.
# Text written in between is not speech, and is left alone.
pattern: '^(?:(?!"role":"assistant","content":\[\{"type":"text"|"type":"tool_use","id":"[^"]*","name":"(?!ToolSearch"))[\s\S])*?"type":"tool_use","id":"[^"]*","name":"mcp__plugin_woofer_woofer__say"(?:(?!"type":"tool_use","id":"[^"]*","name":"mcp__plugin_woofer_woofer__say")[\s\S])*?"type":"tool_use","id":"[^"]*","name":"(?!mcp__plugin_woofer_woofer__say"|ToolSearch")(?:(?!"type":"tool_use","id":"[^"]*","name":"mcp__plugin_woofer_woofer__say")[\s\S])*?"type":"tool_use","id":"[^"]*","name":"mcp__plugin_woofer_woofer__say"(?:(?!"type":"tool_use","id":"[^"]*","name":"(?!ToolSearch"))[\s\S])*?"role":"assistant","content":\[\{"type":"text"(?:(?!"type":"tool_use","id":"[^"]*","name":"(?!ToolSearch"))[\s\S])*$'
---
