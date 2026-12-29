"""Capture the reconstruction's screens for audits by playing recorded command routes.

Each screen starts from a new session on the player's installation (or, for the screens no
recorded route reaches, from a session given with --session) and reaches its state only
through the command boundary (`--commands`), then opens a window or list the way its button or
menu item does (`--screen`, `--menu-item`). The routes start with the default random seed (12)
and were recorded with the desktop's default preferences, so they stay in step with
`centurions-tools replay` given the same preferences. The command lists and screenshots are
written to `--out` (default `analysis/captures`, ignored).
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

from repository import ROOT

KEYPAD = {"1": (-1, 1), "2": (0, 1), "3": (1, 1), "4": (-1, 0), "6": (1, 0), "7": (-1, -1), "8": (0, -1), "9": (1, -1)}
SIMPLE = {"C": "Continue", "E": "EndTurn", "R": "RunEnemyTurn", "P": "BeginPromotion", "X": "CancelMenu",
          "K": "ResumeCombatSelection"}
NUMBERED = {"L": ("StoreLoot", "slot"), "S": ("ShootEnemy", "body"), "A": ("AttackEnemy", "body")}


def command(token):
    """One route token as a command: a keypad digit moves the party that way; C Continue, E End
    Turn, R the enemy's turn, P leave the booty screen, X cancel a menu, K resume the combat
    selection, Y or N answer a question, L<slot> store booty in the crate, S<body> shoot and
    A<body> strike a creature."""
    if token in KEYPAD:
        dx, dy = KEYPAD[token]
        return {"Move": {"dx": dx, "dy": dy}}
    if token in SIMPLE:
        return SIMPLE[token]
    if token in ("Y", "N"):
        return {"Choose": {"answer": token == "Y"}}
    name, field = NUMBERED[token[0]]
    return {name: {field: int(token[1:])}}


def route(text):
    """The commands of a route written as tokens, each optionally repeated with *count."""
    commands = []
    for item in text.split():
        token, _, count = item.partition("*")
        commands += [command(token)] * int(count or 1)
    return commands


# A new mission of The Thunder of Guns: the prologue at (3, 3) ends on the equipment cargo pod.
TREASURE = ["ImportStarters", {"EnterMission": {"name": "The Thunder of Guns"}}] + route("3 C*10")
# The cargo pod stored in the crate, the welcome dialogue, and the party free on the field.
FIELD = TREASURE + route("L0 P C*8")
# The walk east and south to the first random battle, at (14, 25), up to the first warrior's turn.
COMBAT = FIELD + route("6*15 3*9 1*13 R")
# The battle won by shooting an enemy in range when one is, to the booty screen.
VICTORY = COMBAT + route(
    "E*3 R E R S13 R*3 S10*2 R S10*6 R S12*2 R S11 R*2 S11 S12 E R E*3 R E S13 R E R E*4 S14 R E R"
    " E*4 S14 R E*5 S15 R E*5 S15 R E*5 S15")
# The battle lost by ending every turn until the enemy leaves; the wounded party dies walking on.
DEFEAT = COMBAT + route(
    "E*3 R E R E R*3 E R E*3 R E R E R*3 E R E*3 R E R E R*3 E R E*3 R E R E R*3 E R E*3 R E R E "
    "R*3 E R E*3 R E R E R*3 E R E*3 R E R E R*3 E R E*3 R E R E R*3 E R E*3 R E R E R*3 E R E*3 "
    "R E R*4 E R E*3 R E R*4 E R E*3 R E R*4 E R E*3 R E R*4 E R E*3 R E R*4 E R E*3 R E R*4 E R "
    "E*3 R E R*4 E R E*3 R E R*4 E R E*3 R E R*4 E R E*3 R E R*4 E R E*2 R E R*4 E R E*2 R E R*4 "
    "E R E*2 R E R*4 E R E*2 R E R*4 E R E R E R*4 E R E R E R*4 E R E R E R*4 E R*2 E R*4 E R*2 "
    "E R*4 E R*2 E R*4 E R*3 6*4")

# Screen name -> (route, desktop options, what the capture shows).
SCREENS = {
    "logo": (None, ["--screen", "logo"], "the logo"),
    "title": (None, ["--screen", "title"], "the title screen"),
    "squad": (None, ["--screen", "squad"], "the Modify Squad screen"),
    "intro": (None, ["--screen", "intro"], "the introduction text"),
    "field": (FIELD, [], "the field screen, the party free at (3, 3)"),
    "treasure": (TREASURE, [], "the booty screen of a scripted treasure (the cargo pod)"),
    "crate": (FIELD, ["--screen", "crate"], "the crate window with the stored cargo pod"),
    "conditions": (FIELD, ["--screen", "conditions"], "the status pop-up of conditions"),
    "modifiers": (FIELD, ["--screen", "modifiers"], "the status pop-up of modifiers"),
    "archives": (FIELD, ["--screen", "archives"], "the creature page of the first Archives entry"),
    "end-mission": (FIELD, ["--screen", "end-mission"], "the End This Mission question"),
    "items": (FIELD, ["--screen", "items"], "the Items window on the first warrior"),
    "trade": (FIELD, ["--screen", "trade"], "the trade window on the first two warriors"),
    "quit": (FIELD, ["--screen", "quit"], "the quit question"),
    "warrior-edit": (FIELD, ["--screen", "warrior-edit"], "the Warrior Edit question"),
    "editor": (None, ["--screen", "editor"], "the warrior editor"),
    "item-editor": (None, ["--screen", "item-editor"], "the item editor"),
    "editor-level": (None, ["--screen", "editor-level"], "the warrior editor after three level advances"),
    "editor-scans": (None, ["--screen", "editor-scans"], "the warrior editor's scan selection"),
    "combat": (COMBAT, [], "the battle screen on the first warrior's turn"),
    "targeting": (COMBAT + ["BeginFireTargets"], [], "the firearm target selection in battle"),
    "creature": (COMBAT, ["--screen", "creature"], "the creature page of the first enemy in battle"),
    "combat-result": (COMBAT + route("E*3 R E R S13"), ["--hold-last"],
                      "the battle screen as a shot's steps begin to play"),
    "booty": (VICTORY, [], "the booty screen after the battle is won"),
    "partyloss": (DEFEAT, [], "the screen after the party is lost"),
}
# Screens no fixture-free route reaches yet; each needs a session given with --session.
NEEDS_SESSION = {
    "shop": (None, [], "the shop window: needs a session saved in a shop (the shops are on maps 5 and 9)"),
    "allies": (None, ["--screen", "allies"], "the creature page of the first ally held over from a battle"),
    "promotion": (["BeginPromotion"], [], "a promotion: needs a session on an emptied booty screen whose warrior"
                  " has earned his next level (the first battle gives 154 of about 2050 points)"),
}


def capture(name, binary, game, out, session=None, help_on=False):
    """Captures one screen into `out`; returns the problems the game reported."""
    route, options, _ = SCREENS[name] if name in SCREENS else NEEDS_SESSION[name]
    out.mkdir(parents=True, exist_ok=True)
    preferences = out / "preferences.json"
    preferences.write_text(json.dumps({"enabled": help_on}))
    args = [str(binary), str(game), "--capture", str(out / f"{name}.png"),
            "--preferences-path", str(preferences), "--roster-path", str(out / "warriors.json")]
    if route:
        commands = out / f"{name}.commands.json"
        commands.write_text(json.dumps(route) + "\n")
        args += ["--commands", str(commands)]
    if session:
        args += ["--session", str(session)]
    result = subprocess.run(args + options, capture_output=True, text=True, timeout=120)
    problems = [line for line in result.stderr.splitlines() if line.startswith("capture ")]
    if result.returncode:
        problems.append(f"exit {result.returncode}")
    return problems


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("screens", nargs="*", help="screens to capture (default: every recorded screen)")
    parser.add_argument("--game", type=Path, default=ROOT / "NewCenturions" / "TheNewCenturions")
    parser.add_argument("--binary", type=Path, default=ROOT / "target" / "release" / "centurions-desktop.exe")
    parser.add_argument("--out", type=Path, default=ROOT / "analysis" / "captures")
    parser.add_argument("--session", type=Path, help="a saved session to start from (shop, allies, promotion)")
    parser.add_argument("--help-on", action="store_true", help="keep Pop-Up Help on")
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    if args.list:
        for name, (route, _, about) in SCREENS.items():
            print(f"{name:13} {len(route or []):4} commands  {about}")
        for name, (_, _, about) in NEEDS_SESSION.items():
            print(f"{name:13} session        {about}")
        return 0
    names = args.screens or list(SCREENS)
    failed = False
    for name in names:
        if name not in SCREENS and name not in NEEDS_SESSION:
            parser.error(f"unknown screen {name}")
        if name in NEEDS_SESSION and not args.session:
            parser.error(f"{name} needs --session")
        problems = capture(name, args.binary, args.game, args.out, args.session, args.help_on)
        failed |= bool(problems)
        print(f"{name}: {'; '.join(problems) or args.out / (name + '.png')}")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
