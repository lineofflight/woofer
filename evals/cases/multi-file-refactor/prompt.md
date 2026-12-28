---
description: A rename across six files and a test run, slow enough to say so first.
tags: [english, slow, multi-step, tools]
max_turns: 20
allowed_tools: [Read, Glob, Grep]
---

We call our customers members now. Rename customer to member throughout: the two files named after them, the functions and variables, the column headings, what the desk prints and the README. The tests take either word but not a mix, so leave test.sh as it is, and run sh test.sh until it passes.
