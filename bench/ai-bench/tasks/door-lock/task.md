# door-lock

Write a command-line program for a keypad door lock. It is started as `main <code>`, reads commands from standard input, one per line, and prints one line for each. Everything the program prints, error messages included, goes to standard output.

`<code>` is the secret code: 4 to 8 ASCII digits (`0`–`9`, nothing else). With no argument, more than one, or a code that breaks this rule, print `error: the code must be 4 to 8 digits` and exit with code 2 without reading the input.

The lock has a clock that starts at 0 seconds and only moves with `wait`. It starts locked.

A command is a word and its arguments, separated by one or more spaces or tabs. Surrounding whitespace (including a trailing `\r`) is ignored, and blank lines print nothing.

- `enter <digits>` tries a code.
  - While locked out: prints `locked out (<n>s left)`, where `n` is the seconds until the lockout ends. Nothing else happens, even for the right code.
  - When unlocked: prints `already unlocked`.
  - When locked: the right code (exactly the same text as the secret) prints `unlocked`, unlocks the door and resets the count of wrong tries. A wrong code adds one wrong try and prints `wrong code (<n> left)`, where `n` is `3 − wrong tries`. Wrong tries are counted since the start, the last unlock or the last lockout; the third one prints `locked out for 60s` instead and starts a lockout of 60 seconds; when it ends, the door is locked and the wrong tries are back to 0.
- `lock` prints `locked` and locks the door, or `already locked` when it is locked (or locked out).
- `wait <seconds>` moves the clock forward by a whole number of seconds (0 or more) and prints `time <t>`, the new clock. An unlocked door locks itself 30 seconds after it was unlocked: if that moment comes during the wait (or at its end), print `time <t> (locked automatically)` instead.
- `change <old> <new>` changes the secret. It needs the door unlocked: otherwise it prints `unlock first`. With the door unlocked, a wrong `<old>` prints `wrong code` (this does not count as a wrong try), a `<new>` that is not 4 to 8 digits prints `error: the code must be 4 to 8 digits`, and otherwise it prints `code changed`.
- `status` prints `locked`, `locked out (<n>s left)`, or `unlocked (<n>s until it locks)` where `n` is the seconds until the door locks itself.

The arguments of `enter` and `change` must be ASCII digits only and `wait` takes ASCII digits only (no sign, no decimal point). A line that is not one of these commands, has a wrong number of arguments, or has an argument that breaks these rules prints `error: line <n>: bad command` (lines counted from 1, blank lines included) and changes nothing.

When the input ends, exit with code 0, or with code 1 if any line was a bad command.

Example: `main 1234` with input

```
enter 1111
enter 1234
status
wait 10
change 1234 98765
wait 25
enter 1234
dance
```

prints

```
wrong code (2 left)
unlocked
unlocked (30s until it locks)
time 10
code changed
time 35 (locked automatically)
wrong code (2 left)
error: line 8: bad command
```

and exits with code 1. The unlock reset the wrong tries, so the last `enter 1234` (the old code by then) is the first wrong try again.
