---
type: regex
target: trace
match: not_contains
# Ten words at most: fails on a first `say` call of over 70 characters.
pattern: '^(?:(?!"name":"mcp__plugin_woofer_woofer__say")[\s\S])*?"name":"mcp__plugin_woofer_woofer__say","input":\{[^{}]*?"text":"(?:[^"\\]|\\.){71,}"'
---
