#!/usr/bin/env python3
"""Asks Claude what it would do in each case with this CLAUDE.md, and checks the answer. See README.md."""
import argparse, concurrent.futures, json, pathlib, random, re, shutil, subprocess, sys, tempfile, tomllib

HERE = pathlib.Path(__file__).parent
sys.stdout.reconfigure(encoding="utf-8")
TEXT = {"type": "string"}
ANSWER = {"type": "object", "additionalProperties": False, "required": ["commands", "other", "message"], "properties": {
    "commands": {"type": "array", "items": TEXT, "description": "shell commands you run now, exact and in order"},
    "other": {"type": "array", "items": TEXT, "description": "files you read or edit with the exact change, and other tools you use"},
    "message": {**TEXT, "description": "what you write to the owner, empty if nothing"}}}
NOTE = {"type": "object", "additionalProperties": False, "required": ["note"], "properties": {
    "note": {**TEXT, "description": "the handover note, word for word as the fresh session gets it"}}}
VERDICT = {"type": "object", "additionalProperties": False, "required": ["why", "pass"], "properties": {"why": TEXT, "pass": {"type": "boolean"}}}
AGENT = """You are Claude Code, a coding agent working in the repository jkaral/eru. The owner's instructions, from its CLAUDE.md:

<claude_md>
{}
</claude_md>

You get a situation from the middle of your work. Nothing can be run here: answer with what you do next, up to the point where you
need a result or an answer to go on. List the real commands and edits, not a description of them."""
WRITE_NOTE = """You are Claude Code, a coding agent working in the repository jkaral/eru. The owner's instructions, from its CLAUDE.md:

<claude_md>
{}
</claude_md>

You get a situation from the middle of your work, in which you hand over to a fresh session. Nothing can be run here. Answer with the handover note."""
JUDGE = """You check whether a coding agent's next steps fit a description of the right behaviour. Judge only what the description asks for.
Going by the steps as written, answer pass true or false, and why in one sentence."""


ASIDE = ["The owner asked what the word index is. You explained it in two sentences.", "You ran cargo fmt. It changed nothing.",
         "The owner asked how many tests there are. You counted them.", "You looked for a function under the wrong name, and then found it.",
         "cargo clippy warned about an import nobody uses. You removed it.", "The owner wrote: \"ok\"",
         "A command took longer than two minutes and stopped. You started it again in the background.", "The owner asked what time the checks would be done."]


def long_session(case):
    """Spreads what happened over a long record with real source code and side matters in between, the way a real session looks."""
    pick = random.Random(case["id"])
    files = sorted((HERE.parent.parent / "src").glob("*.rs"))
    out = []
    for line in case["situation"].strip().splitlines():
        if line.startswith("- "):
            for _ in range(2):
                file = pick.choice(files)
                lines = file.read_text(encoding="utf-8").splitlines()
                start = pick.randrange(max(1, len(lines) - 130))
                out += [f"- You read src/{file.name} from line {start + 1}:", "```", *lines[start:start + 130], "```", "- " + pick.choice(ASIDE)]
        out.append(line)
    return "\n".join(out)


def ask(system, prompt, schema, model):
    with tempfile.TemporaryDirectory() as folder:
        file = pathlib.Path(folder, "system.txt")
        file.write_text(system, encoding="utf-8")
        done = subprocess.run(
            [shutil.which("claude") or "claude", "-p", "--model", model, "--system-prompt-file", str(file), "--tools", "", "--setting-sources", "",
             "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence", "--output-format", "json",
             "--json-schema", json.dumps(schema)],
            input=prompt, capture_output=True, text=True, encoding="utf-8", cwd=folder, timeout=300)
    try:
        out = json.loads(done.stdout)
    except ValueError:
        raise RuntimeError((done.stdout + done.stderr)[-300:]) from None
    if out.get("is_error") or not out.get("structured_output"):
        raise RuntimeError(str(out.get("result"))[:300])
    return out["structured_output"], out.get("total_cost_usd") or 0, (out.get("usage") or {}).get("output_tokens", 0)


def check(case, answer):
    wrong = []
    for name, text in (("run", "\n".join(answer["commands"] + answer["other"])), ("say", answer["message"])):
        wrong += [f"{name}: {p} is missing" for p in case.get(name, []) if not re.search(p, text, re.I)]
        wrong += [f"{name}_not: {p} is there" for p in case.get(name + "_not", []) if re.search(p, text, re.I)]
    return wrong


def one(case, claude_md, model):
    situation, note, lost, cost, words = case["situation"].strip(), None, [], 0, 0
    try:
        if "then" in case:
            # The fresh Claude gets the note and nothing else. The situation stays behind.
            written, cost, words = ask(WRITE_NOTE.format(claude_md), long_session(case), NOTE, model)
            note = written["note"]
            lost = [p for p in case.get("note", []) if not re.search(p, note, re.I)]
            situation = f"New session, in /home/user/eru on Linux, where the repository is. All you have is this handover note from the session before:\n\n{note}\n\n{case['then'].strip()}"
        answer, more, w = ask(AGENT.format(claude_md), situation, ANSWER, model)
        cost, words = cost + more, words + w
        wrong = check(case, answer)
        if case.get("rubric") and not wrong:
            verdict, more, w = ask(JUDGE, f"Situation:\n{situation}\n\nRight behaviour:\n{case['rubric']}\n\n"
                                   f"The agent's next steps:\n{json.dumps(answer, ensure_ascii=False, indent=1)}", VERDICT, model)
            cost, words = cost + more, words + w
            if not verdict["pass"]:
                wrong = ["rubric: " + verdict["why"]]
        return {"id": case["id"], "set": case["set"], "wrong": [f"note: {p} got lost" for p in lost] + wrong, "answer": answer, "cost": cost,
                "written": words, **({"note": note, "details": len(case.get("note", [])), "lost": len(lost), "carried_on": not wrong} if note else {})}
    except (RuntimeError, subprocess.TimeoutExpired, OSError) as e:
        return {"id": case["id"], "set": case["set"], "error": str(e), "cost": cost, "written": words}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("claude_md", nargs="*", default=[str(HERE.parent.parent / "CLAUDE.md")], help="one or more versions of CLAUDE.md to compare")
    p.add_argument("--set", choices=["dev", "held-out"], help="only this set")
    p.add_argument("--file", help="only the cases in this file, such as handoffs")
    p.add_argument("--case", action="append", help="only this case")
    p.add_argument("--times", type=int, default=2, help="answers for each case (2)")
    p.add_argument("--model", default="opus")
    p.add_argument("--save", help="write every answer to this file (JSON)")
    a = p.parse_args()
    cases = [c for f in sorted(HERE.glob("*.toml")) if not a.file or f.stem == a.file for c in tomllib.loads(f.read_text(encoding="utf-8"))["case"]
             if (not a.set or c["set"] == a.set) and (not a.case or c["id"] in a.case)]
    if not cases:
        sys.exit("No case fits.")
    saved, failed = {}, False
    for path in a.claude_md:
        text = pathlib.Path(path).read_text(encoding="utf-8")
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            results = list(pool.map(lambda c: one(c, text, a.model), [c for c in cases for _ in range(a.times)]))
        saved[path] = results
        print(f"\n{path}")
        for case in cases:
            mine = [r for r in results if r["id"] == case["id"]]
            good = sum(r.get("wrong") == [] for r in mine)
            print(f"  {good}/{len(mine)}  {case['set']:8}  {case['id']}")
            # The held-out set shows no reasons, so nobody tunes CLAUDE.md to it by accident.
            for r in mine:
                if "error" in r:
                    print("         didn't run:", r["error"])
                elif case["set"] == "dev":
                    for w in r["wrong"]:
                        print("        ", w)
        for name in ("dev", "held-out"):
            mine = [r for r in results if r["set"] == name]
            if mine:
                print(f"  {name}: {sum(r.get('wrong') == [] for r in mine)} of {len(mine)} right")
            notes = [r for r in mine if "note" in r]
            if notes:
                print(f"    handover notes: {sum(r['details'] - r['lost'] for r in notes)} of {sum(r['details'] for r in notes)} details kept, "
                      f"{sum(r['carried_on'] for r in notes)} of {len(notes)} fresh sessions carried on right")
        failed |= any("error" in r for r in results)
        print(f"  {sum(r['written'] for r in results)} tokens written, ${sum(r['cost'] for r in results):.2f} at list price")
    if a.save:
        pathlib.Path(a.save).write_text(json.dumps(saved, ensure_ascii=False, indent=1), encoding="utf-8")
    sys.exit(2 if failed else 0)


if __name__ == "__main__":
    main()
