# reg-vm

Write a command-line program that runs a program for a small register machine. The machine's program is read from standard input; what it prints goes to standard output. The program takes no arguments.

## Program text

- Each line holds at most one instruction. A `;` starts a comment that runs to the end of the line. Spaces and tabs may appear before, between and after tokens, and blank lines are allowed.
- A line may start with one label definition: a label name followed by `:`, either alone (`loop:`) or before the line's instruction (`loop: add r0, r0, 1`). A label stands for the next instruction at or after its line. A label after the last instruction stands for the end of the program.
- An instruction is its name followed by its operands, separated by commas: `add r0, r1, 5`. Instruction names are lowercase.
- There are eight registers, `r0` to `r7`. Each holds a 64-bit signed integer and starts at 0.
- A value operand (`a` and `b` below) is a register or an integer literal: an optional `-` followed by decimal digits (`7`, `-12`, `007`), within the 64-bit signed range -9223372036854775808 to 9223372036854775807.
- A label name is a letter or `_` followed by letters, digits and `_`, and is not a register name. Label names are case-sensitive.

| instruction | effect |
|---|---|
| `set r, a` | r = a |
| `add r, a, b` | r = a + b |
| `sub r, a, b` | r = a - b |
| `mul r, a, b` | r = a × b |
| `div r, a, b` | r = a ÷ b, truncated toward zero: -7 ÷ 2 = -3 |
| `mod r, a, b` | r = the remainder of a ÷ b, which has the sign of a: -7 mod 2 = -1, 7 mod -2 = 1 |
| `jmp L` | continue at label L |
| `jz a, L` | continue at L if a is 0 |
| `jnz a, L` | continue at L if a is not 0 |
| `jlt a, b, L` | continue at L if a < b |
| `push a` | push a onto the data stack |
| `pop r` | pop the top of the data stack into r |
| `call L` | push the position of the next instruction onto the call stack, then continue at L |
| `ret` | pop a position from the call stack and continue there |
| `print a` | print a in decimal on its own line |
| `halt` | stop |

`r` is a register and `L` a label name. The machine starts at the first instruction and stops after `halt` or when it reaches the end of the program. The data stack and the call stack are separate, start empty and hold at most 1000 entries each.

## Errors

If the program text is invalid, print `error: line <n>` to **standard output**, where `<n>` is the 1-based line number of the first invalid line, and exit with code 2 without running anything. A line is invalid if its instruction name is unknown, it has the wrong number of operands, an operand is not of the kind the instruction needs, a literal is out of range, it defines a label that an earlier line already defined, or it uses a label that no line defines.

While running, the machine stops with an error when an instruction would produce a result outside the 64-bit signed range, divides or takes `mod` by zero, pops an empty stack, pushes onto a full stack (1000 entries), or when it has already executed 100000 instructions and has not stopped. Everything printed so far stays. Then print `error: line <n>` to **standard output**, where `<n>` is the line of the instruction that failed (for the limit, the line of the instruction that would have been the 100001st), and exit with code 1.

Otherwise exit with code 0.

## Example

```
$ cat sum.vm
        set r0, 0          ; sum
        set r1, 5          ; counter
loop:   add r0, r0, r1
        sub r1, r1, 1
        jnz r1, loop
        print r0
        call twice
        print r0
        halt
twice:  mul r0, r0, 2
        ret
$ reg-vm < sum.vm
15
30
$ printf 'set r1, 9223372036854775807\nprint r1\nadd r1, r1, 1\nprint r1\n' | reg-vm
9223372036854775807
error: line 3
```
