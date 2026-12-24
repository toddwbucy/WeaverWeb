# Brief: a person installs, and a coding session stages

The operator ruled on 2026-12-24 that a coding session through the hooks saves and stages loops
and never installs one. In the operator's words: "Putting that code onto a server or onto a VM
appliance, onto a Weaver agent that's already registered in our system, that's a mechanical act
of copying files over and restarting the service. That can be run by whoever already has the
authority to set up the account. And if it's the user that's saying, yeah, I like this loop, I
authorize and approve, when he clicks that button, the mechanicals of that are happening under
his account, not Claude Code's." And: "I don't think Claude Code even needs to touch the
internals of the agent. Everything he needs to touch should be in Weaver Web." The same ruling
approved the door's change: "the hooks door's install_loop ask becomes stage for approval (the
agent page shows the staged loop with an Install button), remove_loop likewise".

This act is the Spec of that ruling, before its code:

1. The install, and gate-con's enrollment with it, and the removal happen only on a person's click
   on the agent page. This reverses section 2.17's "An install a session asks has no person
   confirming it at the time" and the hooks' `install_loop`; the planned hooks enrollment is
   withdrawn.
2. A session stages a loop: a saved version it names becomes an install request for a person.
   The operator approved this shape on 2026-12-24:
   - the staging is reported to the session in its answer, and in `changes` once a person acts
     on it;
   - the request shows on the agent's Loop lane with Install and Dismiss, and a count on the
     Agents list;
   - any person holding `install-loop` on the agent may approve;
   - one request per agent and loop name, the latest replacing the one before;
   - a Dismiss is recorded in the audit;
   - the requests are dropped when the agent leaves the hooks;
   - approving is the existing Install form, filled in from the request; the person's install
     stays the page's own act, under the person's session, grants and the ceiling.
   A session stages a removal of a loop by name in the same shape, by the same ruling: it becomes
   a request a person approves with the existing Remove form, filled in from the request, or
   dismisses. Every other choice of the text is marked as its own election, pending the
   operator's word.
3. `install_loop` and `remove_loop` leave the door, by the same ruling. Until the code act lands,
   the tree still serves them, and the text says so where it names them.
4. `loops` and `read_loop` read the agent through admin-con. The Spec says whether a session
   needs them, given the operator's second sentence; where it does not, they leave the door
   too.
5. No code, test or migration. The code is a later act, after this text is graded.
