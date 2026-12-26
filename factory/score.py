"""Scores a reading of a page against its correct text.

    python3 factory/score.py <correct text> <reading> [<reading> ...]

Prints the share of the page's words that the reading has, and how many of its words aren't on the page.
Ignores case, punctuation, LaTeX commands and word order, so it does not notice text in the wrong order.
"""
import collections
import re
import sys

SAME = {
    "₀": "0", "₁": "1", "₂": "2", "₃": "3", "₄": "4", "₅": "5", "₆": "6", "₇": "7", "₈": "8", "₉": "9",
    "²": "2", "°": " ", "\\theta": "θ", "\\pi": " π ", "\\sin": " sin ", "\\cos": " cos ", "\\tan": " tan ",
}


def words(text):
    text = re.sub(r"```.*?```", "", text, flags=re.S).lower()
    for a, b in SAME.items():
        text = text.replace(a, b)
    text = re.sub(r"\\\w+", " ", text)  # other LaTeX commands
    text = re.sub(r"['’]", "", text)
    text = re.sub(r"(?<=\d),(?=\d{3})", "", text)  # 12,000 = 12000
    text = re.sub(r"(\d) \. (\d)", r"\1.\2", text)
    text = re.sub(r"[_{}^$*]", "", text)  # C_3H_8 = c3h8
    return re.findall(r"\d+\.\d+|\d+|[a-zθπ]+", text)


def score(truth, reading):
    truth, reading = (collections.Counter(words(t)) for t in (truth, reading))
    found = sum((truth & reading).values())
    return 100 * found / max(sum(truth.values()), 1), sum(reading.values()) - found


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    truth = open(sys.argv[1], encoding="utf-8").read()
    for path in sys.argv[2:]:
        found, extra = score(truth, open(path, encoding="utf-8").read())
        print(f"{found:4.0f}% found  {extra:4} extra  {path}")
