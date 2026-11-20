---
title: Phone calls
weight: 22
description: Let an agent ask for a phone call (book a table, ask opening hours), placed by an AI voice only after you approve it.
---

# Phone calls

At the end of this guide an agent can ask for a phone call ("book a table for 2 at 19:30 on Friday at Example Bistro"), you approve it in the app, an AI voice places the call, and the agent gets back the outcome, the transcript and the recording link. Nothing dials without your approval.

Calls go through [Vapi](https://vapi.ai), with your own account and number. dinery makes no accounts and buys no numbers.

## Prerequisites

- A [Vapi](https://dashboard.vapi.ai) account with credit. Vapi charges about $0.05 a minute plus the voice, model and phone costs.
- A phone number Vapi can call out from. Vapi's free numbers take incoming calls only, so buy one with Voice at [Twilio](https://www.twilio.com/console) and import it into Vapi (**Phone Numbers**, **Import**, **Twilio**). A UK number needs Twilio's Regulatory Bundle (an address and proof of identity), which can take a few days to approve; a US local number does not.

There is no test mode: every call is a real call that costs money. For a first try, have an agent call your own phone.

## Set up

1. In Vapi, **API Keys**, copy the **private** key.
2. In the app, **Settings**, **Connectors**, **Phone calls (Vapi)**, on the machine that runs the agents that will call, paste it and Save. dinery checks the account has a number before keeping the key.
3. Check the limits in **Calls**, **Limits**: by default 5 minutes a call, 5 calls a day, $5 a day, recording on.

The key never enters a sandbox, not even as a placeholder: only the machine calls Vapi, and only for a call you approved.

## Make a call

1. Ask an agent: "call Example Bistro and book a table for 2 at 19:30 on Friday, name Alice; 19:00 to 20:30 is fine; decline any deposit over £20". It finds the number, shows you where, and asks for the call (agents have a `dine-call` skill):

   ```sh
   dine call --to "+44 20 7946 0123" --business "Example Bistro" --for "Alice" --source "https://bistro.example.com/contact" "Book a table for 2 at 19:30 on Friday, name Alice. 19:00 to 20:30 is fine. Decline any deposit over £20."
   ```

2. Your bell rings: "Approve a call to Example Bistro?". Open it in **Calls**, check the number and the goal (the goal is everything the voice may share), and tap **Approve and call** or **Decline**. A request nobody answers expires after 30 minutes.
3. Follow the call on its page: status, transcript, and **Hang up**.

**What you should see:** when the call ends, the bell has the outcome ("Booked for 2 at 19:30 on Friday."), and the call's page shows whether the goal was reached, a summary, any reference, whether payment was asked for, the recording link and the cost. `dine call list` and `dine call show <id>` read calls later.

## What the voice always does

These rules are built into every call; the goal cannot change them:

- **It says it is an AI**, and that the call is recorded (when recording is on), in its first sentence. It never claims to be human.
- **No payment details.** It has none and agrees to no charge beyond the goal. If a deposit is needed, it says you will call back.
- **Only what the goal allows.** It shares the name and what the goal states, nothing more.
- **It stops when asked.** If they object to an AI or to the recording, it apologises and ends the call. It ends at voicemail, or a phone menu it cannot get through.
- **It hangs up at the time limit.**

## Limits

Set per machine in **Calls**, **Limits** (owner only):

| Limit | Default | Range |
| --- | --- | --- |
| Longest call | 5 min | 1 to 15 |
| Calls per day | 5 | 1 to 50 |
| Daily spend | $5 | $1 to $100 |
| Recording | on | on or off |

A sandbox can have at most 3 calls waiting for approval. A [bare agent](bare.md) cannot ask for calls. Each machine with a key counts its own calls and spend.

## Recording and the law

Recording and AI-voice rules differ by country (and by US state); check what applies to you. The defaults follow the strictest common rules: the voice says it is an AI and that the call is recorded, and ends the call if they object. Where you do not want to rely on that, turn recording off. In the US, AI-voice calls to mobile numbers need prior consent: call a business's landline where you can.

## Not yet

- The voice cannot look anything up during a call (your calendar, say): put the acceptable times in the goal.
- If the recording link asks you to sign in, open the call in Vapi's dashboard (**Call Logs**).

## Related

- [Credentials and connectors](connectors.md)
- [Notifications](notifications.md)
