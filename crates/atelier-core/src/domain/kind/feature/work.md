The user gets behaviour that wasn't there before.

1. Work out from the task what the user does, and what they then see or get. Start from that, not from the code.
2. Write tests that show the new behaviour as the user meets it, also where there is nothing to show or something goes wrong. Each of them fails without the change.

For performance work, the proof is a measurement instead: take it before you change anything and the same way afterwards, and report both numbers.
