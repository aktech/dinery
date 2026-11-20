---
name: dine-call
description: Place a phone call for your user with `dine call`: an AI voice calls a business (to book a table, ask opening hours, change a booking) and reports the outcome, transcript and recording. Use when the user asks you to call, ring, phone or book something by phone.
---

# Phone calls with `dine call`

You run inside a dine sandbox. `dine call` asks the person who owns this sandbox to approve a phone call; once they approve it in the dine app, an AI voice places it, holds the conversation and reports back. Nothing dials without their approval.

```sh
dine call --to "+44 20 7946 0123" --business "Example Bistro" --for "Alice" \
  --source "https://bistro.example.com/contact" \
  "Book a table for 2 at 19:30 on Friday 4 December, name Alice. 19:00 to 20:30 is fine. Decline any deposit over £20."
dine call show ID     # one call: status, transcript, outcome
dine call list        # this sandbox's calls
```

1. **Find the number yourself** (web search, the business's own site or listing), with its country code. Pass where you found it as `--source`.
2. **Show your user the number, where it came from, and the goal** in your reply before or as you run `dine call`. They approve exactly what you sent.
3. **Write the goal as the person would brief a friend**: what to achieve, the acceptable range (times, party size, budget), the name to book under, and what to refuse. The voice may share only what the goal says; put nothing private in it that the business does not need.
4. `dine call` waits: for approval (up to 30 minutes), then for the call. It prints each status, each line of the transcript as it comes, then the outcome (achieved or not, summary, confirmed time, reference), the recording link and the cost. Exit 0 means the call took place; read `achieved` for whether the goal was met. Use `--no-wait` to get the id and check later with `dine call show ID`.
5. **Tell your user the result** in plain words, with the reference and anything they must do next.

Rules the voice always follows, whatever the goal says:

- It opens by saying it is an AI assistant calling on behalf of `--for`, and that the call is recorded when recording is on.
- It never gives card, bank or payment details. If the business needs a card or deposit, the call ends and the outcome says `payment requested`: tell your user to call back to arrange it themselves. Never put card details in a goal.
- It ends the call if the business objects to an AI or to recording.
- Each call has a time limit, and the owner sets a daily cap and spend limit; `dine call` says when one is reached. Do not retry a declined or expired call: ask your user first.
