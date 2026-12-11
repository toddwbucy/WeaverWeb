"""fake_harness: a stand-in for the harness's end of the loop seam, version 3
(weaver-loop/3), for a wire's test on the console (weaver-web Spec 2.16 and 8.4;
WeaverAgent's weaver-harness-loop-contract, sections 1 to 3, at cffb87ef). Standard library only. It reaches no agent: the pair it serves is a
socket pair made here, and every return it sends is a fixed frame.

A wire's test runs one pass of its wire file through it:

    import fake_harness
    import wire                      # the draft beside its test

    result = fake_harness.run_pass(wire.on_turn, "the turn's text")
    assert result.ended_by == "end"
    assert result.asks == ["seated", "first_turn", "decode", "end"]
    assert result.reply == {"decode": 1}

run_pass opens pass 1 on a fresh pair, calls on_turn(board, text) on the loop's end, and
answers each ask on the harness's end, in the order they arrive, with ANSWERS or with the
answers it is given. A decode is answered with a generation, its decode counted from 1
within the pass. A write is kept in STATE, one dict held for the stand-in's whole run and
never cleared between passes, and answered true; a read gives the newest value written
under its key, {"found": True, "value": v}, or {"found": False} where none was, so a
wire's test can read back in a later pass what an earlier one wrote. An answer given for
"write" of False keeps nothing, as a write the harness's tee did not take; one given for
"read" is sent as it is, None among them, a state member that did not answer. A pass may
start with the agent's prepared state preloaded: run_pass(..., state={key: value}) writes
each value into STATE before the pass, as a seeded agent starts with its seed, so a test
copies the heads it reads under state/ (weaver-web Spec 6.4) and checks a read of them. It reads
each frame as the harness's relay would and records it. An end
or a refuse ends the pass. The result says how the pass ended, every ask in order, each
ask's frame, each decode's delta, the end's reply, what on_turn raised, and the breach
the board met or the harness's end found, if any.

The board's own module, weaver_board, stands beside this file, carried byte for byte
from WeaverAgent's loop-runner."""

import copy
import socket
import threading

import weaver_board

# The default answer to a read: the newest value in STATE under its key. A private object,
# compared by identity, so an answer a test gives for "read", a string among them, is sent
# as it is and never taken for the default.
FROM_STATE = object()

# One fixed answer per ask of the closed list that is answered, of the contract's form
# (section 2.2): nothing seated, a first turn, room left, a flush and a recall that find
# nothing, no shape, a decode completed, a write taken, and a read from STATE. A decode's answer is a generation's members
# but its count, which the serve adds; an answer given for "decode" may be a halt's
# members, {"halted": r}, as well.
ANSWERS = {
    "seated": False,
    "first_turn": True,
    "fullness": {"resident": 0, "capacity": 4096},
    "flush": None,
    "recall": None,
    "shape": None,
    "decode": {"text": "the fake's answer", "finish": "completed", "resident": 0,
               "capacity": 4096, "cut": None},
    "write": True,
    "read": FROM_STATE,
}

# The values written, by key, for the stand-in's whole run: the newest write wins.
STATE = {}

# How long either end waits for the other before the pass is called stuck, in seconds.
WAIT = 30


class Result:
    """A pass as the harness saw it."""

    def __init__(self):
        self.asks = []
        self.frames = []
        self.ended_by = None
        self.deltas = []
        self.delta = None
        self.reply = None
        self.raised = None
        self.broken = None
        self.harness_broke = None

    def __repr__(self):
        return ("Result(asks=%r, ended_by=%r, raised=%r, broken=%r, harness_broke=%r)"
                % (self.asks, self.ended_by, self.raised, self.broken, self.harness_broke))


def _serve(sock, number, answers, result):
    """The harness's end of one pass: each ask read and answered until an end or a
    refuse. A frame that breaks the contract ends the serve, named in the result."""
    decodes = 0
    try:
        while True:
            frame = weaver_board.read_frame(weaver_board.recv_frame(sock))
            weaver_board.check_loop_frame(frame, number)
            result.frames.append(frame)
            if frame["kind"] == "refuse":
                result.ended_by = "refuse"
                return
            name = frame["ask"]
            result.asks.append(name)
            if name == "end":
                result.ended_by = "end"
                result.reply = frame["reply"]
                return
            value = answers[name]
            if name == "write":
                if value is True:
                    STATE[frame["key"]] = weaver_board.exact(frame["value"])
            elif name == "read" and value is FROM_STATE:
                key = frame["key"]
                value = {"found": True, "value": STATE[key]} if key in STATE else {"found": False}
            elif name == "decode":
                decodes += 1
                result.deltas.append(frame["delta"])
                result.delta = frame["delta"]
                value = dict(value, decode=decodes)
            weaver_board.send_frame(sock, weaver_board.encode(
                {"kind": "return", "pass": number, "tag": frame["tag"], "value": value}))
    except (weaver_board.Refused, weaver_board.Closed) as e:
        result.harness_broke = e


def run_pass(on_turn, text, answers=None, number=1, state=None):
    """One pass of on_turn over a fresh pair, as section 3 orders it, each of state's
    values written into STATE first, each by its key, as the board writes a value. On a
    wire that raises or returns without ending its pass, the pass is refused as the runner
    refuses it, and the result keeps what was raised."""
    if state:
        for key, value in state.items():
            if not isinstance(key, str):
                raise ValueError("a preloaded key is text: %r" % (key,))
            STATE[key] = weaver_board.exact(copy.deepcopy(value))
    given = dict(ANSWERS)
    if answers:
        unknown = sorted(set(answers) - set(ANSWERS))
        if unknown:
            raise ValueError("an answer for an ask outside the closed list: %r" % unknown[0])
        given.update(answers)
    harness_end, loop_end = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
    harness_end.settimeout(WAIT)
    loop_end.settimeout(WAIT)
    result = Result()
    serving = threading.Thread(target=_serve, args=(harness_end, number, given, result), daemon=True)
    serving.start()
    board = weaver_board.Board(loop_end)
    board._open(number)
    try:
        try:
            on_turn(board, text)
            if not board.ended:
                raise weaver_board.Limit("on_turn returned without ending its pass")
        except BaseException as e:
            result.raised = e
            if not board.ended and board.broken is None:
                try:
                    for tag in board.outstanding:
                        board._settle(tag)
                    board.refuse()
                except BaseException:
                    pass
        serving.join(WAIT)
        if serving.is_alive():
            result.harness_broke = weaver_board.Closed("the harness's end was still waiting")
        result.broken = board.broken
    finally:
        loop_end.close()
        harness_end.close()
    return result
