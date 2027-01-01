# Declare: the steps from Pair to Build

Declare is the Workbench's steps from Pair to Build, with the Adapter page and a setup's Pair page
beside them. They stand on the operator's rulings of 2026-11-16 (setup pages) and their addendum, of
2026-11-23 to 2026-11-25, and of 2026-12-31, when the older way to build an agent left the site and
its addresses began to lead to the Workbench. Spec sections 6.2 and 6.6 carry the rules in full, and
`stages.md` lists the parts with their backing. The declaration screen of the rulings of 2026-11-11
retired on 2026-11-28; the rows it saved stay.

## The steps

- **Before the first agent**, the console connects the operator's Hugging Face account once, as a
  console setting. The setting accepts a read-only or a read-write token, held sealed, and the
  console never writes to Hugging Face except on an explicit push in Train (Spec 2.15).
- **Pair** is the first page of stage 1 and the one place an agent is named. It says what to do at
  the appliance, whose setup script the operator runs at its console, and lists the appliances that
  wait. One form holds the appliance, the agent's name, the code, and the fingerprint to compare in
  four rows of four groups. A miss writes nothing. The setup is a virtual machine; a host comes
  later.
- **The setup's Pair page** shows the box's report at the pairing stage once it is paired, read
  only, or the cause it was refused (the operator's ruling of 2026-11-24), and ends with the
  directories as mounted, each at the place the report gives (the operator's second walk, of
  2026-12-03). Weaver Web lists and formats no disk.
- **Model.** The declaration starts here: a decoder this server holds, or a Hugging Face repository
  and a pick from its files, a split model one choice with all its parts. An adapter is optional,
  zero or one (the operator's ruling of 2026-11-18), and is picked on the Adapter page. The models
  directory's need is judged against the directory the box reports, a warning only.
- **Place.** The cards the box reports, the context length from the box's max-tokens-per-turn to the
  model's maximum, read from the file's header, and the turn context. A kept card that a later
  report lacks is named. The fit is held until the room plan and is called planned, since only a
  load measures.
- **Build** is one press: the model ready on this server, the model copied and the tuple written by
  Confirm, the agent made, and the model checked. Confirm stands only once every member of the tuple
  is read. The tuple stays in the database and no screen draws its members. With no adapter picked
  the agent loads its base alone.

The trace is never written to the agent's state or anywhere the agent can reach, on the operator's
word of 2026-11-17: it goes to this server, which stores it outside the agent's reach.

## The rules

- **Every pane carries its status**, healthy states included, and its backing where the browser's
  "Show build status" switch is on. The page names its stage once, and no pane does.
- **A waiting pane names what it waits on**, and no pane shows a value it did not read.
- **A step not yet reached is no link**, and a step done opens again.
- **What the version does not offer is never live**, so a step never accepts what a load refuses.
- **A confirmed setup is drawn as its record**, with no input, no browse and no pick, since it never
  changes.
- **One unit, GiB**, serves every size in the flow.
