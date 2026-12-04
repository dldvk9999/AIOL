# json-people

Write a command-line program that filters people from a JSON document on standard input.

- Standard input is a JSON array of objects with the fields `name` (string), `age` (integer), `city` (string) and optionally `email` (string or `null`). Other fields may be present and are ignored.
- The first argument is a city name. Without it, print `usage: json-people <city>` to standard error and exit with code 2.
- Print the people who are adults (`age >= 18`) and whose `city` equals the argument ignoring letter case, one per line as `<name> (<age>)`, oldest first; people of the same age in alphabetical order by name.
- People without an email (missing or `null`) get ` [no email]` appended to their line.
- If nobody matches, print `no matches`.
- If the input is not valid JSON or does not have this shape (for example a missing `age`, or an `age` that is not an integer), print `error: invalid input` to standard error and exit with code 1.

Example: with argument `seoul` and input

```json
[{"name": "Kim", "age": 30, "city": "Seoul", "email": "kim@example.com"},
 {"name": "Lee", "age": 17, "city": "Seoul", "email": null},
 {"name": "Park", "age": 30, "city": "SEOUL"}]
```

the output is

```
Kim (30)
Park (30) [no email]
```
