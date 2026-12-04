# anagrams

Write a command-line program that groups anagrams.

- Standard input contains words separated by whitespace (spaces, tabs, newlines). Words consist of lowercase or uppercase ASCII letters; compare them lowercased. Repeated words count once.
- Two words are anagrams if they have the same letters with the same multiplicities (e.g. `listen` and `silent`).
- Print each group of two or more distinct anagram words on its own line: the lowercased words sorted alphabetically and separated by single spaces. Order the lines alphabetically by their first word.
- If there is no such group, print nothing.

Example input: `Listen silent enlist google tinsel banana inlets`
Output: `enlist inlets listen silent tinsel`
