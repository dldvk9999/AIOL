# rate-limit

Write a command-line program that decides which requests a rate limiter lets through. It is started as `main <limit> <window>` and reads a request log from standard input. Everything the program prints, error messages included, goes to standard output.

`<limit>` and `<window>` are whole numbers from 1 to 1000000, written in ASCII digits with no sign. Otherwise (or with a different number of arguments) print `error: usage: main <limit> <window>` and exit with code 2 without reading the input.

Each line of the input is a request: `<time> <client>`, separated by one or more spaces or tabs, with surrounding whitespace (including a trailing `\r`) ignored. `<time>` is a whole number of seconds from 0 to 1000000000 in ASCII digits. `<client>` is 1 to 32 characters, each an ASCII letter, digit, `.`, `_` or `-`. Blank lines are skipped. Times never go down from one request to the next; equal times are fine.

A request from a client is allowed when that client had fewer than `<limit>` allowed requests in the last `<window>` seconds, that is, at times `t'` with `time − window < t' ≤ time` (requests at the same time count). Denied requests do not count. For each request print one line:

- `<time> <client> allow`, or
- `<time> <client> deny <n>`, where `n` is how many seconds from `time` until this client's next request would be allowed.

After the last request, print `--` and then one line per client that sent a request, sorted by name (byte order): `<client> allowed=<a> denied=<d>`. Exit with code 0.

If a line is not a request as described, or its time is less than the previous request's, print `error: line <n>: bad request` or `error: line <n>: time goes backwards` (lines counted from 1, blank lines included) after the lines printed so far, print nothing else and exit with code 1.

Example: `main 2 10` with input

```
0 ana
3 ana
5 bob
9 ana
13 ana
13 ana
13 ana
```

prints

```
0 ana allow
3 ana allow
5 bob allow
9 ana deny 1
13 ana allow
13 ana allow
13 ana deny 10
--
ana allowed=4 denied=2
bob allowed=1 denied=0
```

At 9, `ana` already has 2 allowed requests after `9 − 10`, and the one at 0 leaves the window 1 second later. At 13 only times after 3 count, so two requests pass.
