# todo-file

Write a command-line to-do list that keeps its data in a file named `todo.json` in the current directory (create it when needed; its format is up to you).

Commands (the first argument):

- `add <text...>` — the remaining arguments joined with single spaces form the task text (it must not be empty). Prints `added <id>`. Ids start at 1 and increase by one with every add; ids of removed tasks are never reused.
- `done <id>` — marks the task done. Prints `done <id>`.
- `remove <id>` — deletes the task. Prints `removed <id>`.
- `list` — prints every task in id order as `<id> [ ] <text>` or, for done tasks, `<id> [x] <text>`. With no tasks it prints `no tasks`.

Errors:

- `done` or `remove` with an id that is not an existing task (including a non-number): print `error: no task <id>` (the argument as given) to standard error, exit code 1.
- A missing command, an unknown command, `add` without text, or `done`/`remove` without an id: print `usage: todo add <text> | done <id> | remove <id> | list` to standard error, exit code 2.

Example session:

```
$ todo add buy milk
added 1
$ todo add call mom
added 2
$ todo done 1
done 1
$ todo list
1 [x] buy milk
2 [ ] call mom
```
