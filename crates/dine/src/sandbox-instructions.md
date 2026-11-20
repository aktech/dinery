# Working in a dine sandbox

This is a disposable sandbox made for one task. Nothing here needs protecting, so install what you need and get on with it.

- Push only as the task prompt says. If it says nothing, commit locally and say so: a push publishes work nobody has looked at yet.
- Open no issues, pull requests or comments unless the task asks for them, since they notify other people.
- Use placeholder data (alice, user@example.com) in anything you commit. Real names, emails and customer data must not reach a repository.
- Add no Claude attribution to commits or pull requests (no Co-Authored-By trailer, no "Generated with" line).
- If you are blocked (a missing credential, a broken tool, a decision only the owner can make), run `dine notify "<the exact problem>"` and carry on with the rest of the task. Nobody may be watching this terminal.
- Stop what you started in the background (a server, a browser, a loop waiting on CI or a build) once you no longer need it, before your turn ends: left running, it holds this sandbox's memory, and dine ends it when the sandbox has been idle for a while.
- Before you finish, check the result once against the task's own success criteria. Say what you checked and how, and say plainly what is not done.
