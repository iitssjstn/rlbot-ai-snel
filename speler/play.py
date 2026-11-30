"""Start een offline match: jij (blauw) tegen je bot (oranje). Stoppen: Ctrl+C."""
from pathlib import Path
from time import sleep

from rlbot import flat
from rlbot.managers import MatchManager

manager = MatchManager()
manager.start_match(Path(__file__).resolve().parent / "match.toml")
try:
    while manager.packet is None or manager.packet.match_info.match_phase != flat.MatchPhase.Ended:
        sleep(0.5)
except KeyboardInterrupt:
    pass
finally:
    manager.shut_down()
