# CodeMirror 5.65.18

The editor of the IDE, vendored: no package manager fetches it, and no build step touches it.

- From the npm registry's tarball `codemirror-5.65.18.tgz`, whose sha512 matched the registry's integrity
  `sha512-Gaz4gHnkbHMGgahNt3CA5HBk5lLQBqmD/pBgeB4kQU6OedZmqMBjlRF0LSrp2tJ4wlLNPm2FfaUd1pDy0mdlpA==`.
- `lib/codemirror.js`, `lib/codemirror.css` and `LICENSE` of the tarball, unchanged. No mode is vendored: the
  compiler's lexer colours the code.
- `SHA256SUMS` records each file's sha256. The build of `CkLang.IDE.Server` refuses a file that does not match it.
