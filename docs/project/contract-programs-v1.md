# A program that talks to an agent - contract

**Status:** DRAFT of 2026-12-30, version 1. The operator approved what it does on that day. Its times
and sizes may still move before the code is merged, and nothing else should.

This page is all that the author of a program needs. A **program** here is any program of yours that
wants to send messages to one agent and read its replies.

## 1. What a program is to Weaver Web

An entry with a **name**, an **owner** (a person), **one agent**, and a **key** of its own.

- **It can send messages to that agent and read what came of them.** It can do nothing else: it
  loads, unloads and changes nothing.
- **It works only while its owner may talk to that agent.** Its owner or an admin can end it at any
  time.
- **The talk's page and Weaver Web's record say which program sent a message, and whose it is.**
- **One message at a time,** and a number of messages for each day that its owner sets.
- People may talk to the same agent meanwhile. The messages wait in line, and each gets its own
  reply.

**A talk is all that is said between a load and an unload,** and a person does both. That stretch is
a **run**, and it has a name. The agent remembers within it.

## 2. How to ask

HTTPS, on Weaver Web's own address, with JSON both ways. Three asks:

| Ask | It does |
| --- | --- |
| `GET /programs/v1/talk` | says how the talk stands, with its last turn |
| `POST /programs/v1/messages` | sends one message |
| `GET /programs/v1/messages/<number>` | says what came of a message, with its reply |

- **The key goes in the header** `Authorization: Bearer <key>`, and nowhere else. An ask that has it
  in its address is refused. The key is shown once, when the entry is made. It is a line of text
  with no spaces: keep it in a file that only your program reads.
- **Check the server's certificate.** The person who makes the entry tells you which one to trust.
- An ask with a body has `Content-Type: application/json`. Its body is one JSON object with exactly
  the members that this page names.
- **Read no more into an answer than this page says,** and pass over a member that you do not know:
  later versions may add some.
- At most two asks at once. A third is refused as `busy`.

## 3. How the talk stands

`GET /programs/v1/talk`

```json
{"agent":{"name":"writer","state":"loaded"},"run":"2026-12-30T04:19:02.113Z-writer-0123456789abcdef","takes":"messages","last_number":12,"under_way":null,"today":{"sent":12,"most":500,"again_at":"2026-12-31T00:00:00Z"},"last_turn":{"turn":"t-4","by":{"kind":"program","name":"example","number":12},"state":"answered","text":"I would go left.","cut":null}}
```

| Member | It holds |
| --- | --- |
| `agent.state` | `loaded`, `ready` (its machine runs, it is not loaded), `in_transition`, or `not_connected` |
| `run` | the run that is loaded, `null` where none is or its name is not known yet |
| `takes` | `messages`; `later`, while recorded turns are played to it again; `none`, where that did not come out right and this run never takes a message; or `null` where no run is loaded |
| `last_number` | the highest number that this program ever sent, `0` at first |
| `under_way` | the number of its message that has no end yet, or `null` |
| `today` | how many it sent today, how many it may, and when the count begins again. A day is a day in UTC |
| `last_turn` | the last turn of this run, whoever sent it, or `null` where it has none |

**`last_turn.by`** has a `kind`: `person`; `program`, with its `name`, and with its `number` where
it is your own; `played_on`, for the message that a person changed when they played a recorded talk
on from one of its turns; `agent`, for a turn that the agent opened itself; or `not_known`. It never
names a person. `state`, `text` and `cut` are those of section 5, and `waiting` where the turn is
not over. **The agent's record reaches Weaver Web a moment after the reply does**, so right after an
end the last turn may still be the one before.

**So this ask is how a program finds its place again:** after its own restart, after a talk was
played on from an earlier turn, or whenever it did not see the last reply itself.

## 4. Sending a message

`POST /programs/v1/messages`

```json
{"number":13,"run":"2026-12-30T04:19:02.113Z-writer-0123456789abcdef","text":"You are at the river. What do you do?"}
```

- **`number`** is your own, a whole number from 1 to 9007199254740991. **Each new message has a
  higher one than every message before it,** over all runs. Gaps are fine.
- **`run`** is the run that the message is meant for, from section 3. If another one is loaded by
  now, nothing is sent.
- **`text`** is what the agent reads, not empty. Written as a JSON string it has at most 48000
  bytes, so a line break counts two. The agent sees the text alone: say in it who speaks, if that
  matters.

**The answer comes at once and does not wait for the reply:** status 202, with the message as
section 5 draws it. Its state is then `waiting`.

### The same number again

**The same number with the same run and text sends nothing.** It answers, with status 200, how that
message stands. So where an answer was lost on its way, send the very same ask again. A number is
remembered for as long as the entry stands, over a restart of your program and of Weaver Web.

**A message goes to the agent once or not at all, and never twice.**

## 5. What came of a message

`GET /programs/v1/messages/13?wait=30`

**`wait` is how long the ask may be held open,** 0 to 30 seconds, and 0 where it is left out. The
answer comes as soon as the message has its end. If the time passes first, the state is `waiting`,
and you ask again. A reply may take many minutes, and nothing is lost if you ask later or if the
line breaks.

```json
{"number":13,"run":"2026-12-30T04:19:02.113Z-writer-0123456789abcdef","turn":"t-5","state":"answered","text":"I swim across.","cut":null,"why":null}
```

| `state` | It means | What to do |
| --- | --- | --- |
| `waiting` | no end yet. It may stand in line behind another message, or the agent waits for a person to answer something | ask again |
| `answered` | `text` is the whole reply | go on |
| `no_reply` | the agent ended the turn and chose to say nothing | your rule |
| `stopped` | the turn ended without its reply: a person stopped it, the agent was unloaded, or its loop failed. `why` says which | look at the talk, then your rule |
| `refused` | the message did not reach the agent, or the agent did not take it, and no turn ran. `why` says it | a new number, if you still want it sent |
| `not_known` | it was sent, and Weaver Web could not learn what became of it | section 6 |
| `gone` | it had its end, and its reply is not here to read: a person removed the record, or the record does not hold it | nothing brings back what was removed |

- `turn` is the turn's name, `null` until it is known.
- **`cut`** is `null` for a whole reply, `length` where the reply reached its longest length, and
  `capacity` where the agent's context is full. After `capacity` the talk cannot go on for long.
- `why` is a sentence for a person. **Do not read it by program.**
- `answered`, `no_reply`, `stopped`, `refused` and `gone` are ends. Only an end can become `gone`.
  Where the record is more than ten minutes late the state is `gone` until it comes.

## 6. When it is not known

If Weaver Web stops in the short time after a message left and before it heard of its turn, it
cannot tell if the agent got it. It looks in the agent's record for one turn of that run with that
text that nobody else sent. If it finds exactly one, the message gets that turn and its end. Else
the state is `not_known`, and it can still change to an end later.

**Weaver Web never sends such a message again by itself.** A `not_known` message is not under way,
so you may send a new one. Before you do:

1. ask how the talk stands (section 3), and look at the last turn;
2. look at your own side: is what you would have done with the reply done?
3. only then send the message again, with a new number.

## 7. When an ask is refused

```json
{"refused":"another_run","say":"Another run is loaded now, so nothing was sent.","run":"2026-12-30T09:00:00.000Z-writer-fedcba9876543210"}
```

**`refused` is one word of this table.** `say` is a sentence for a person. **Nothing was sent, and
the number is not used up,** so the same ask may be tried again where the table says so. They are
judged in this order, and the first that holds is the answer. **A number that stands already with
the same run and text is never refused by the rows after `number_used`, but by `unavailable`:** it
answers how it stands, as section 4 says. **After `unavailable` alone a number may be used up
though nothing was sent,** so send the very same ask, and not another text with that number.

| `refused` | Status | When | Try again? |
| --- | --- | --- | --- |
| `key_unknown` | 401 | no key, or one that is not known | no |
| `busy` | 503 | more than two asks at once, or the server has no room now | after 2 seconds |
| `program_ended` | 403 | its owner or an admin ended the program | no |
| `owner_may_not` | 403 | its owner may not talk to this agent any more | no, until a person changes that |
| `malformed` | 400 | the ask is not of this page's shape, or its body has more than 1048576 bytes | no, mend it |
| `text_too_long` | 400 | with `bytes` and `most` | with a shorter text |
| `number_unknown` | 404 | asked for a number that was never sent | no |
| `number_used` | 409 | the number stands with another run or text | with a higher number |
| `number_passed` | 409 | it was never sent, and a higher one was. With `last_number` | with a higher number |
| `not_connected` | 503 | the agent's machine is off, or cannot be reached | later. A person may have to act |
| `not_loaded` | 409 | the agent is not loaded, or is on its way up or down | later, the same |
| `another_run` | 409 | another run is loaded than the one named. With `run` | ask how the talk stands first |
| `later` | 409 | recorded turns are being played to it | after some seconds |
| `takes_none` | 409 | this run never takes a message | no. A person must load the agent anew |
| `one_under_way` | 409 | a message of this program has no end yet. With its `number` | when that one has its end |
| `day_used` | 429 | the day's count is used up. With `again_at` | after that time |
| `unavailable` | 503 | Weaver Web cannot read or write its records now, so it sends nothing | the very same ask, after 2 seconds |

**An ask that gets no answer at all, or one that is not of this page** (a line that broke, a status
500): send the very same ask again after 2 seconds. That is safe by section 4.

## 8. What counts, and what is kept

- **The day's count counts messages that were taken** (status 202). A refusal and a repeated number
  do not count. A number that stays used though its message never left counts too: Weaver Web could
  not give it back. Its state is `refused`, or `not_known` where not even that could be written.
- **Kept with each number:** the run, the turn, a digest of the text, the times and the state. **Not
  the text and not the reply:** both are read from the agent's record, which a person may remove.
- The key is kept as a digest. A lost key cannot be shown again: the owner makes a new one, and the
  old one ends. The numbers go on.
- Each message is on Weaver Web's record with the program's name and its owner, and never with its
  text.

## 9. A program's day, as an example

1. Ask how the talk stands. If `takes` is not `messages`, wait and ask again.
2. If `under_way` holds a number, ask for that one first.
3. Take a number higher than `last_number`. **Write it down with the text before you send.**
4. Send. Where no answer comes, send the same again.
5. Ask for the number with `wait=30` for as long as its state is `waiting`. For `not_known` do as
   section 6 says, and for any other state as the table of section 5 says.
6. Act on the reply, and write down that you did. Go to 3.
