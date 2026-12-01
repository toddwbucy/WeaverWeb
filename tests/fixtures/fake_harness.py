"""fake_harness: a stand-in for the harness's end of the loop seam, for a wire's test on
the console (weaver-web Spec 2.16 and 8.4; WeaverAgent's weaver-harness-loop-contract,
sections 1 to 3). Standard library only. It reaches no agent: the pair it serves is a
socket pair made here, and every return it sends is a fixed frame.

A wire's test runs one pass of its wire file through it:

    import fake_harness
    import wire                      # the draft beside its test

    result = fake_harness.run_pass(wire.on_turn, "the turn's text")
    assert result.ended_by == "turn"
    assert result.asks == ["seated", "turn_context", "flush", "turn"]

run_pass opens pass 1 on a fresh pair, calls on_turn(board, text) on the loop's end, and
answers each ask on the harness's end, in the order they arrive, with ANSWERS or with the
answers it is given. It reads each frame as the harness's relay would and records it.
A turn or a refuse ends the pass. The result says how the pass ended, every ask in
order, each ask's frame, the turn's delta, what on_turn raised, and the breach the board
met or the harness's end found, if any.

The board's own module, weaver_board, stands beside this file, carried byte for byte
from WeaverAgent's loop-runner."""

import socket
import threading

import weaver_board

# One fixed answer per ask of the closed list but the turn, of the contract's form
# (section 2.2): nothing seated, an independent context, a first turn, room left, a
# flush and a recall that find nothing, and no shape.
ANSWERS = {
    "seated": False,
    "turn_context": "independent",
    "first_turn": True,
    "fullness": {"resident": 0, "capacity": 4096},
    "flush": None,
    "recall": None,
    "shape": None,
}

# How long either end waits for the other before the pass is called stuck, in seconds.
WAIT = 30


class Result:
    """A pass as the harness saw it."""

    def __init__(self):
        self.asks = []
        self.frames = []
        self.ended_by = None
        self.delta = None
        self.raised = None
        self.broken = None
        self.harness_broke = None

    def __repr__(self):
        return ("Result(asks=%r, ended_by=%r, raised=%r, broken=%r, harness_broke=%r)"
                % (self.asks, self.ended_by, self.raised, self.broken, self.harness_broke))


def _serve(sock, number, answers, result):
    """The harness's end of one pass: each ask read and answered until a turn or a
    refuse. A frame that breaks the contract ends the serve, named in the result."""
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
            if name == "turn":
                result.ended_by = "turn"
                result.delta = frame["delta"]
                return
            value = answers[name]
            weaver_board.send_frame(sock, weaver_board.encode(
                {"kind": "return", "pass": number, "tag": frame["tag"], "value": value}))
    except (weaver_board.Refused, weaver_board.Closed) as e:
        result.harness_broke = e


def run_pass(on_turn, text, answers=None, number=1):
    """One pass of on_turn over a fresh pair, as section 3 orders it. On a wire that
    raises or returns without ending its pass, the pass is refused as the runner refuses
    it, and the result keeps what was raised."""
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
