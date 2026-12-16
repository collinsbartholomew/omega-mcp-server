# PearAI — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

## To be researched

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.
