Something doesn't behave as it should.

1. Reproduce it before you change anything, with a test if one can show it, and otherwise with exact steps.
2. Find the cause, and make sure that it explains everything that was seen. Don't fix a symptom.
3. Fix the cause. The same repro fails before the fix and passes after it. If it is a test, it stays in the project.
4. Say in the report what the cause was, and what the repro showed before and after.

If you can't reproduce it, don't guess at a fix. Ask the user if they could know what is missing. Otherwise end with a report that says what you tried and what you found.

If something is too slow, the repro is a measurement: take it the same way before and after the fix, and report both numbers.
