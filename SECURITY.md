# Security

Mote turns a program into a page and a back end, and checks the program on
the way: a hole there (a program that `mote check` passes reaching what it
should not, a back end that answers a caller it should refuse, a rule that
does not hold) is a security problem in Mote, not only in that program.

## Reporting

Please do not open a public issue for a vulnerability. Write to
**security@motelang.com** with what you found, how to make it happen (a
`.mote` file is best), and what it gives an attacker. You will get an answer
within a week; once a fix is out, the report is credited in the changelog
unless you would rather it were not.

## What is supported

Only the latest release is supported: fixes are made to it and not to older
ones.
