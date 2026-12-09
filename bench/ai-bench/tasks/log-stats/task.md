# log-stats

Write a command-line program that summarizes an access log read from standard input.

- Line endings (`\n` or `\r\n`) are not part of the line.
- Each valid line has exactly four fields separated by single spaces: `<method> <path> <status> <ms>`, where `method` is one or more uppercase ASCII letters, `path` starts with `/` and has no spaces, `status` is an integer from 100 to 599 and `ms` is a non-negative integer. Any other line (including empty lines) is skipped.
- Output:

```
requests <number of valid lines>
skipped <number of skipped lines>
status <code> <count>        one line per status code, ascending by code
p50 <ms>
p95 <ms>
max <ms>
slowest <path>
```

- Percentiles use the nearest-rank method: sort the latencies ascending; the p-th percentile is the element at 1-based position `ceil(p / 100 * n)`.
- `slowest` is the path of the line with the highest latency; on ties, the earliest such line.
- With no valid lines, print only the `requests 0` and `skipped <k>` lines.
