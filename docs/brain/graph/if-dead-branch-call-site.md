# if-dead-branch-call-site

A call in a dead if branch still counts as a call site: it turns inlining into wrapping and ckc flow prints an empty name

- Kind: finding
- Named-by: agent
- Born: 2026-10-06

## Edges
- concerns -> if-else-delivered
- built -> commit:18ad6143
