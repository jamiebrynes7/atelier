The code gets better, and its behaviour stays the same.

1. Find the tests that pin the behaviour which must stay. Write the missing ones before you move anything, against the code as it is, and in a commit of their own. Test from outside of what you will move, so that they can stay as they are.
2. Change the code in small steps, and run these tests after each one.
3. They pass unchanged afterwards. If one has to change after all, say in the report which one and why that isn't a change in behaviour.

Don't change behaviour along the way. If you come across a bug, ask the user whether to fix it here.
